# Copyright 2026 Steven Cutting
"""The done check, cases 4 and 5: a receiver that misbehaves, and the disk limits."""

from collections import Counter
from collections.abc import Sequence
from datetime import timedelta
from http import HTTPStatus
from pathlib import Path

import pytest
from done_compare import Received, compare, no_loss
from done_harness import CI, Application, Report, Scale, with_limits
from done_workload import FILLING, SERIES
from duckdb_files import closed_files
from receiver import Receiver
from support import until

MIB = 1024 * 1024
LEAVE = timedelta(seconds=1)
"""A limit on the end of a run, for a receiver that will not answer."""


def failed_pushes(application: Application) -> int:
    """Give how many pushes the writer has counted as failed."""
    failures: int = application.parent.report().snapshot["push_failures"]
    return failures


def lost_after_store(reports: Sequence[Report]) -> Counter[tuple[str, str]]:
    """Give the rows that each run counted as lost with a file, by run and table."""
    lost = Counter[tuple[str, str]]()
    for report in reports:
        for table in FILLING:
            lost[report.run_id, table] += report.table(table)["lost_after_store"]
    # Without those that lost none.
    return +lost


def swept(report: Report) -> int:
    """Give the rows of others that a writer lost, as its counter and its log both say."""
    count: int = report.snapshot["swept_rows_lost"]
    records = [r for r in report.warnings if r["transect_event"] == "swept_file_lost"]
    assert sum(record["transect_rows_lost"] for record in records) == count
    return count


def assert_used_its_limit(report: Report) -> None:
    """Check that a writer tried its final push for as long as it may, and no longer."""
    assert LEAVE * 0.9 < timedelta(seconds=report.closing_took) < 2 * LEAVE


def test_down_slow_and_a_lost_confirmation(root: Path, receiver: Receiver, scale: Scale) -> None:
    """Case 4: nothing is lost, and writing and storing go on meanwhile."""
    # The files of two parts wait at once, and stay below the disk limit.
    part = scale.rows // 5
    receiver.go_down()
    with Application(root, receiver, scale.config, FILLING) as application:
        # A paced write returns once its rows are stored.
        application.write(part)
        until(lambda: failed_pushes(application) > 0)
        assert closed_files(root) != []
        slow = receiver.hold_next()
        receiver.come_back()
        until(slow.arrived.is_set, timeout=scale.patience)
        application.write(part)
        assert len(receiver.pushes()) == 1
        receiver.lose_next_confirmation()
        slow.let_go.set()
        application.write(scale.rows - 2 * part)
        reports = application.end()
    first, lost, repeat, *rest = receiver.pushes()
    assert (first.status, lost.status, repeat.status) == (201, 201, 200)
    assert (lost.run_id, lost.file_number, lost.sha256) == (
        repeat.run_id,
        repeat.file_number,
        repeat.sha256,
    )
    assert {push.status for push in rest} <= {201}
    assert receiver.most_at_once() == 1
    _, missing = compare(receiver.files(), reports)
    assert missing == {}
    no_loss(reports)
    assert list(root.glob("*.duckdb*")) == []


@pytest.mark.parametrize("down", [True, False], ids=["down", "slow"])
def test_a_block_ends_within_its_limit(
    root: Path, receiver: Receiver, scale: Scale, *, down: bool
) -> None:
    """Case 4: also while no answer comes, and the next writer delivers what was left."""
    held = receiver.hold_next()
    if down:
        receiver.go_down()
    config = with_limits(scale.config, shutdown_timeout=LEAVE)
    with Application(root, receiver, config, SERIES) as application:
        application.write(100)
        reports = application.end()
    assert_used_its_limit(reports[-1])
    assert all(timedelta(seconds=report.closing_took) < 2 * LEAVE for report in reports)
    assert closed_files(root) != []
    held.let_go.set()
    if down:
        receiver.come_back()
    with Application(root, receiver, scale.config, SERIES, tasks_to_start=0) as recovery:
        reports += recovery.end()
    _, missing = compare(receiver.files(), reports)
    assert missing == {}
    no_loss(reports)
    assert list(root.glob("*.duckdb*")) == []


@pytest.mark.parametrize("left", [False, True], ids=["own", "left"])
def test_a_refusal_costs_that_files_rows(
    root: Path, receiver: Receiver, scale: Scale, *, left: bool
) -> None:
    """Case 4: they are counted in every run that had rows in it, or by the next writer."""
    receiver.refuse_next("not wanted")
    if left:
        receiver.go_down()
    with Application(root, receiver, scale.config, FILLING, final_push=not left) as application:
        application.write(scale.waiting if left else scale.rows)
        if not left:
            # The senders are told while they are there.
            until(
                lambda: lost_after_store(application.reports()).total() > 0,
                timeout=scale.patience,
            )
        reports = application.end()
    if left:
        receiver.come_back()
        with Application(root, receiver, scale.config, FILLING, tasks_to_start=0) as recovery:
            reports += recovery.end()
    refused = Received(receiver.refused(), reports).numbers
    assert len({run_id for run_id, _ in refused}) > 1
    _, missing = compare(receiver.files(), reports, swept=refused if left else None)
    assert missing == refused
    if left:
        assert lost_after_store(reports).total() == 0
    else:
        assert lost_after_store(reports) == {t: len(numbers) for t, numbers in refused.items()}
    assert swept(reports[-1]) == (sum(map(len, refused.values())) if left else 0)
    (record,) = [r for r in reports[-1].warnings if r["transect_event"] == "refused_file"]
    assert record["transect_reason"] == "not wanted"
    # The next file of that writer arrives.
    of_writer = record["transect_source_run_id"]
    first, second, *_ = [p for p in receiver.pushes() if p.run_id == of_writer]
    assert (first.file_number, first.status) == (record["transect_file_number"], 422)
    assert (second.file_number, second.status) == (first.file_number + 1, 201)
    assert list(root.glob("*.duckdb*")) == []


def test_a_receiver_that_always_fails(root: Path, receiver: Receiver, scale: Scale) -> None:
    """Case 4: the files wait and writing goes on, up to the end and in the next writer."""
    receiver.fail_always(HTTPStatus.REQUEST_ENTITY_TOO_LARGE)
    config = with_limits(scale.config, shutdown_timeout=LEAVE)
    with Application(root, receiver, config, FILLING) as application:
        application.write(scale.waiting // 2)
        until(lambda: failed_pushes(application) > 1, scale.patience)
        application.write(scale.waiting - scale.waiting // 2)
        waiting = closed_files(root)
        reports = application.end()
    assert_used_its_limit(reports[-1])
    assert waiting
    assert set(waiting) <= set(closed_files(root))
    with Application(root, receiver, scale.config, FILLING) as application:
        until(lambda: failed_pushes(application) > 1, scale.patience)
        assert {(p.run_id, p.file_number, p.status) for p in receiver.pushes()} == {
            (reports[-1].run_id, 1, HTTPStatus.REQUEST_ENTITY_TOO_LARGE)
        }
        receiver.fail_always(None)
        application.write(scale.rows)
        reports += application.end()
    _, missing = compare(receiver.files(), reports)
    assert missing == {}
    no_loss(reports)
    assert list(root.glob("*.duckdb*")) == []


def test_the_limit_of_a_writer(root: Path, receiver: Receiver, scale: Scale) -> None:
    """Case 5: its oldest files go, and each run with rows in them counts its own."""
    config = scale.config
    if scale.rows == CI:
        config = with_limits(config, run_disk_limit=5 * MIB)
    receiver.go_down()
    with Application(root, receiver, config, FILLING) as application:
        application.write(scale.rows)
        until(lambda: lost_after_store(application.reports()).total() > 0, scale.patience)
        receiver.come_back()
        # No more is lost once the files that wait have gone, so no sender leaves too early.
        until(lambda: closed_files(root) == [], scale.patience)
        reports = application.end()
    _, missing = compare(receiver.files(), reports)
    assert len({run_id for run_id, _ in missing}) > 1
    assert lost_after_store(reports) == {table: len(rows) for table, rows in missing.items()}
    assert swept(reports[-1]) == 0
    assert list(root.glob("*.duckdb*")) == []


def test_the_limit_of_a_root(root: Path, receiver: Receiver, scale: Scale) -> None:
    """Case 5: files that an earlier writer left go too, and the next one counts their rows."""
    receiver.go_down()
    with Application(root, receiver, scale.config, FILLING, final_push=False) as application:
        application.write(scale.waiting)
        reports = application.end()
    left = closed_files(root)
    held = {file: Received([file], reports).numbers for file in left}
    config = with_limits(
        scale.config, root_disk_limit=sum(file.stat().st_size for file in left) - 1
    )
    with Application(root, receiver, config, FILLING, tasks_to_start=0) as recovery:
        until(lambda: recovery.parent.report().snapshot["swept_rows_lost"] > 0, scale.patience)
        # The rows are counted before the file goes.
        until(lambda: closed_files(root) == left[1:], scale.patience)
        assert receiver.pushes() == []
        receiver.come_back()
        reports += recovery.end()
    _, missing = compare(receiver.files(), reports, swept=held[left[0]])
    assert missing == held[left[0]]
    assert swept(reports[-1]) == sum(map(len, missing.values()))
    assert list(root.glob("*.duckdb*")) == []


def test_a_push_holds_its_file(root: Path, receiver: Receiver, scale: Scale) -> None:
    """Case 5: other files go while one is being pushed, and that one is confirmed."""
    config = with_limits(scale.config, run_disk_limit=(5 if scale.rows == CI else 60) * MIB)
    part = scale.rows * 2 // 3
    held = receiver.hold_next()
    with Application(root, receiver, config, FILLING) as application:
        application.write(part)
        until(held.arrived.is_set, scale.patience)
        until(lambda: lost_after_store(application.reports()).total() > 0, scale.patience)
        first = f"{application.parent.run_id}.00000001.duckdb"
        assert (root / first).exists()
        assert len(receiver.pushes()) == 1
        held.let_go.set()
        application.write(scale.rows - part)
        until(lambda: closed_files(root) == [], scale.patience)
        reports = application.end()
    assert [p.status for p in receiver.pushes() if p.file_number == 1] == [HTTPStatus.CREATED]
    assert reports[-1].snapshot["push_failures"] == 0
    _, missing = compare(receiver.files(), reports)
    assert lost_after_store(reports) == {table: len(rows) for table, rows in missing.items()}
    assert missing
    assert swept(reports[-1]) == 0
    assert list(root.glob("*.duckdb*")) == []
