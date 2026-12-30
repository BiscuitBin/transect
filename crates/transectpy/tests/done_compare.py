# Copyright 2026 Steven Cutting
"""Compare what the processes wrote with what the receiver stored, as ticket 40 says.

A file holds the rows of many runs, so every total is of one run and one of its tables, by the
run that each row names.
"""

from __future__ import annotations

from collections import defaultdict
from typing import TYPE_CHECKING

import duckdb_files
from done_workload import expected, table_of

if TYPE_CHECKING:
    from collections.abc import Iterator, Sequence
    from pathlib import Path

    from done_harness import Report

Total = dict[tuple[str, str], set[int]]
"""The numbers of some rows, by run and table."""


class Received:
    """The rows in some files, each of which a process wrote as it is, and none twice."""

    def __init__(self, files: Sequence[Path], reports: Sequence[Report]) -> None:
        """Check each row against its number."""
        self.numbers: Total = defaultdict(set)
        self.positions: dict[str, set[int]] = defaultdict(set)
        self._reports = {report.run_id: report for report in reports}
        for file in files:
            for table in ("request_log", "heartbeat", "payload_log", "job_state"):
                for row in duckdb_files.rows(file, "ops", table):
                    self._add(table, dict(row))

    def _add(self, table: str, row: dict[str, object]) -> None:
        run = self._reports[str(row.pop("_transect_run_id"))]
        position, number = row.pop("_transect_position"), row["number"]
        del row["_transect_observed_time"]
        assert isinstance(position, int)
        assert isinstance(number, int)
        assert 1 <= number <= run.written
        assert table_of(run.tables, number) == table
        assert row == expected(run.index, table, number), "a row is not as it was written"
        assert number not in self.numbers[run.run_id, table], "a row came twice"
        assert position not in self.positions[run.run_id], "a position came twice"
        self.numbers[run.run_id, table].add(number)
        self.positions[run.run_id].add(position)


def writes(report: Report) -> Iterator[tuple[str, set[int]]]:
    """Give the numbers of the rows that a process wrote, table by table."""
    numbers = range(1, report.written + 1)
    for table in report.tables:
        yield table, {n for n in numbers if table_of(report.tables, n) == table}


def compare(
    files: Sequence[Path],
    reports: Sequence[Report],
    *,
    swept: Total | None = None,
    at_most: bool = False,
) -> tuple[Received, Total]:
    """Check every row received, and that each run counted the rows of it that are missing.

    ``swept`` holds the rows of files that a later writer lost, when their runs had ended and
    counted nothing any more: the writers must have counted as many. With ``at_most`` a run may
    have counted more: a row can be stored and its run not hear of it. Gives the missing rows
    too, of time series: a replaced value is not one. Nobody counts the rows of a killed process,
    so all that is asked of it is every row it saw stored.
    """
    received = Received(files, reports)
    missing: Total = {}
    said = [r.snapshot["swept_rows_lost"] or 0 for r in reports if not r.killed]
    assert at_most or sum(said) == sum(map(len, (swept or {}).values()))
    for report in reports:
        seen = set(range(1, report.acknowledged + 1))
        if report.killed:
            assert "job_state" not in report.tables
            assert seen <= received.positions[report.run_id]
            continue
        assert report.snapshot["discarded"] == 0
        # A writer that is cut off can leave a file it was still making, with no row in it yet.
        assert at_most or not report.snapshot["unreadable_databases"]
        for table, wrote in writes(report):
            counters = report.table(table)
            refused = report.counted(table) - sum(
                counters[kind]
                for kind in ("lost_store_failed", "lost_shutdown", "lost_after_store")
            )
            assert counters["accepted"] + refused == len(wrote)
            absent = wrote - received.numbers[report.run_id, table]
            if table == "job_state":
                continue
            done = counters["stored"] + counters["lost_store_failed"] + counters["lost_shutdown"]
            assert at_most or counters["accepted"] == done
            assert counters["purged"] + counters["lost_after_store"] <= counters["stored"]
            if absent:
                missing[report.run_id, table] = absent
            counted = report.counted(table) + len((swept or {}).get((report.run_id, table), ()))
            assert len(absent) == counted or (at_most and len(absent) < counted), (
                report.index,
                table,
                len(absent),
                counted,
            )
    return received, missing


def no_loss(reports: Sequence[Report]) -> None:
    """Check that every row a process wrote was stored, and that none was lost later."""
    for report in reports:
        for table, wrote in writes(report):
            assert report.counted(table) == 0, (report.index, report.snapshot)
            assert report.table(table)["stored"] == len(wrote)
