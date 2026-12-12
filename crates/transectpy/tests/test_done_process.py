# Copyright 2026 Steven Cutting
"""The parent passes its own run id across a real process boundary."""

from __future__ import annotations

from typing import TYPE_CHECKING

from done_harness import Family

if TYPE_CHECKING:
    from pathlib import Path


def test_task_report_survives_its_process(tmp_path: Path) -> None:
    """Normal exits persist exactly the writes and end-of-block counters."""
    reports = tmp_path / "reports"
    with Family(reports, tmp_path / "store", "http://127.0.0.1:1", sweep=False) as family:
        task_id = family.start_task(0)
        family.write([0], 3)
        task = family.end(0)
        parent = family.finish()
    assert task.run_id == task_id
    assert task.parent_run_id == parent.run_id
    assert task.pid != parent.pid
    assert task.writes["request_log"] == [1, 2, 3]
    assert task.snapshot["tables"]["request_log"]["stored"] == len(task.writes["request_log"])
    assert (reports / f"{task_id}.json").exists()
