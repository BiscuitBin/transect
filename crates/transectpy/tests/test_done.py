# Copyright 2026 Steven Cutting
"""The done check of decisions 0013 and 0014: no loss, a burst, and the deaths of processes.

``just py-test`` runs it small, and ``just py-test --sign-off`` at full size.
``test_done_faults.py`` has the cases of the receiver and of the disk limits.
"""

import shutil
import socket
from collections import Counter, defaultdict
from collections.abc import Sequence
from dataclasses import replace
from datetime import timedelta
from http import HTTPStatus
from pathlib import Path

import pytest
from done_compare import compare, no_loss, writes
from done_harness import SIGN_OFF, Application, Process, Report, Scale, with_limits
from done_workload import LIBRARY, MIXED, SERIES, expected
from duckdb_files import change
from receiver import Push, Receiver
from support import until

ENOUGH = 1_000
"""Rows that a run has seen stored before a process is killed."""


def wait_for_enough(process: Process, scale: Scale) -> None:
    """Wait until a process that writes on has seen so many rows stored."""
    until(lambda: process.progress().acknowledged > ENOUGH, scale.patience)


def assert_one_writer(receiver: Receiver, writer: str) -> None:
    """Check that one run pushed every file, numbered from 1 with no gap, one at a time."""
    pushes = [(push.run_id, push.file_number) for push in receiver.pushes()]
    assert pushes == [(writer, number) for number in range(1, len(pushes) + 1)]
    assert receiver.most_at_once() == 1


def assert_producers(receiver: Receiver, reports: Sequence[Report]) -> None:
    """Check who produced the rows, and which component declared a table (ticket 43)."""
    parent = reports[-1]
    wanted = {
        report.run_id: {
            "run_id": report.run_id,
            "service": "billing-worker",
            "host": "another-host" if report.index == 0 else socket.gethostname(),
            "process": "parent" if report is parent else "ingest_task",
            "pid": None if report.index == 0 else report.pid,
            "parent_run_id": None if report is parent else parent.run_id,
        }
        for report in reports
    }
    producers = receiver.producers()
    assert {str(producer["run_id"]) for producer in producers} == set(wanted)
    assert all(producer == wanted[str(producer["run_id"])] for producer in producers)
    components = {name: d["component"] for (_, name), d in receiver.definitions().items()}
    assert components.pop("request_log") == {"name": LIBRARY.name, "version": LIBRARY.version}
    assert set(components.values()) == {None}


def assert_last_values(receiver: Receiver, reports: Sequence[Report]) -> None:
    """Check that the row with the highest position of each slot holds its last value."""
    slot = ("_transect_run_id", "_transect_tenant_org", "job")
    rows = sorted(
        receiver.rows("ops", "job_state"), key=lambda row: int(str(row["_transect_position"]))
    )
    received = {tuple(row[name] for name in slot): row["number"] for row in rows}
    wrote = {
        (report.run_id, *(row[name] for name in slot[1:])): row["number"]
        for report in reports
        for number in sorted(dict(writes(report))["job_state"])
        for row in [expected(report.index, "job_state", number)]
    }
    assert received == wrote


def test_the_check_can_fail(tmp_path: Path, root: Path, receiver: Receiver, scale: Scale) -> None:
    """The comparison finds a row that is missing, changed or there twice, and a wrong count."""
    with Application(root, receiver, scale.config, SERIES, tasks_to_start=1) as application:
        application.write(ENOUGH)
        reports = application.end()
    files = receiver.files()
    task, parent = reports
    compare(files, reports)
    wrong: list[tuple[Sequence[Path], Sequence[Report]]] = [
        ([], reports),
        ([], [replace(task, killed=True), parent]),
        ([*files, files[0]], reports),
        (files, [replace(task, written=task.written + 1), parent]),
        (files, [replace(task, written=task.written - 1), parent]),
        (files, [replace(task, index=parent.index, tables=MIXED), parent]),
    ]
    for stored, said in wrong:
        with pytest.raises(AssertionError):
            compare(stored, said)
    first, *others = files
    for statement, found in (
        ("UPDATE ops.heartbeat SET status = 'other'", "a row is not as it was written"),
        ("UPDATE ops.heartbeat SET _transect_position = 1", "a position came twice"),
    ):
        changed = Path(shutil.copy(first, tmp_path / "changed.duckdb"))
        change(changed, statement)
        with pytest.raises(AssertionError, match=found):
            compare([changed, *others], reports)
    parent.snapshot["swept_rows_lost"] += 1
    with pytest.raises(AssertionError):
        compare(files, reports)
    parent.snapshot["swept_rows_lost"] = 0
    compare(files, reports)
    task.table("heartbeat")["purged"] += scale.rows
    with pytest.raises(AssertionError):
        compare(files, reports)
    task.table("heartbeat")["purged"] -= scale.rows
    compare(files, reports)
    task.table("heartbeat")["lost_shutdown"] += 1
    compare(files, reports, at_most=True)
    with pytest.raises(AssertionError):
        compare(files, reports)


def test_no_loss(root: Path, receiver: Receiver, scale: Scale) -> None:
    """Case 1: nine processes write, and one of them stores and pushes every row."""
    with Application(root, receiver, scale.config, MIXED) as application:
        application.write(scale.rows)
        # The last file closes at its age, while every run still hears what became of it.
        until(
            lambda: all(
                report.snapshot["confirmed_position"] == report.snapshot["last_position"]
                and all(report.table(t)["purged"] == report.table(t)["stored"] for t in SERIES)
                for report in application.reports()
            ),
            timeout=scale.patience,
        )
        reports = application.end()
    received, missing = compare(receiver.files(), reports)
    assert missing == {}
    no_loss(reports)
    assert_last_values(receiver, reports)
    assert_producers(receiver, reports)
    assert_one_writer(receiver, reports[-1].run_id)
    # At the default limits one file holds them all.
    assert len(receiver.files()) > 1 or scale.rows == SIGN_OFF
    assert list(root.glob("*.duckdb*")) == []
    for report in reports:
        assert report.snapshot["role"] == ("sender" if report is not reports[-1] else "writer")
        # Of a keyed slot a file has one row, whatever was stored: so purged is what arrived.
        for table in MIXED:
            assert report.table(table)["purged"] == len(received.numbers[report.run_id, table])


def test_burst(root: Path, receiver: Receiver, scale: Scale) -> None:
    """Case 2: rows come faster than they can be stored, and each is received or counted."""
    with Application(root, receiver, scale.burst, SERIES) as application:
        application.write(scale.rows, paced=False)
        reports = application.end()
    received, missing = compare(receiver.files(), reports)
    assert sum(map(len, missing.values())) > 0
    # Not the parent: the writer's full queue refuses its own rows at once, while those that tasks
    # send wait for a place in it. So a burst can leave the parent no row, each of them counted.
    # Whether its rows need a share of the queue is an open decision.
    for report in reports[:-1]:
        assert received.positions[report.run_id]
    assert all(report.table(table)["lost_shutdown"] == 0 for report in reports for table in SERIES)
    assert reports[-1].snapshot["swept_rows_lost"] == 0
    assert_one_writer(receiver, reports[-1].run_id)
    assert list(root.glob("*.duckdb*")) == []


def test_a_burst_into_a_shutdown_limit(root: Path, receiver: Receiver, scale: Scale) -> None:
    """Case 2 again: no block waits longer than its limit, and what it leaves is counted.

    First the tasks', and then that of a writer alone: the rows of tasks fill its queue.
    """
    config = with_limits(scale.burst, shutdown_timeout=timedelta(microseconds=1))
    with Application(root, receiver, config, SERIES) as application:
        application.write(2)
        for task in application.tasks:
            task.end(scale.rows - 2)
        cut_off = [task.ended() for task in application.tasks]
        application.parent.end()
        parent = application.parent.ended()
    with Application(root, receiver, config, SERIES, tasks_to_start=0) as writer:
        writer.write(2)
        cut_off += writer.end(scale.rows - 2)
    with Application(root, receiver, scale.config, SERIES, tasks_to_start=0) as recovery:
        last = recovery.end()
    received, missing = compare(receiver.files(), [*cut_off, parent, *last], at_most=True)
    assert missing
    for report in cut_off:
        assert received.positions[report.run_id]
        assert sum(report.table(table)["lost_shutdown"] for table in SERIES) > 0
        assert report.closing_took < 1
    assert list(root.glob("*.duckdb*")) == []


def test_a_killed_task(root: Path, receiver: Receiver, scale: Scale) -> None:
    """Case 3: a task that dies in a burst costs only rows that it never saw stored."""
    with Application(root, receiver, scale.config, SERIES) as application:
        # The first task names no pid, so another one dies.
        *others, doomed = application.tasks
        doomed.write_on(paced=False)
        # Not the parent: the burst fills the writer's queue, which refuses its own rows then.
        for task in others:
            task.write(scale.rows // 2)
        wait_for_enough(doomed, scale)
        killed = doomed.kill()
        for task in others:
            task.wrote()
        application.tasks.remove(doomed)
        application.write(scale.rows - scale.rows // 2)
        reports = [killed, *application.end()]
    received, missing = compare(receiver.files(), reports)
    assert missing == {}
    no_loss(reports[1:])
    assert_producers(receiver, reports)
    assert_one_writer(receiver, reports[-1].run_id)
    assert received.positions[killed.run_id]
    assert reports[-1].snapshot["swept_rows_lost"] == 0
    assert list(root.glob("*.duckdb*")) == []


def stored_of(pushes: Sequence[Push], report: Report) -> Sequence[int]:
    """Give the numbers of a run's files that these pushes brought: a failed one brings none."""
    return [
        push.file_number
        for push in pushes
        if push.run_id == report.run_id and push.status == HTTPStatus.CREATED
    ]


def assert_numbered(receiver: Receiver) -> None:
    """Check that the files of each writer are numbered from 1 with no gap."""
    numbers: dict[str, list[int]] = defaultdict(list)
    for run_id, number in sorted({(p.run_id, p.file_number) for p in receiver.pushes()}):
        numbers[run_id].append(number)
    assert all(found == list(range(1, len(found) + 1)) for found in numbers.values()), numbers


def take_over(application: Application, count: int) -> list[Report]:
    """Wait for a task to become the writer, write more rows, and end the tasks one by one.

    So the role goes on from task to task, as each writer ends.
    """
    tasks = [*application.tasks]
    until(lambda: "writer" in {task.progress().snapshot["role"] for task in tasks}, 60)
    for task in tasks:
        task.report()
        task.write(count)
    for task in tasks:
        task.wrote()
    roles = Counter(task.report().snapshot["role"] for task in tasks)
    assert roles == {"writer": 1, "sender": len(tasks) - 1}
    reports: list[Report] = []
    while tasks:
        task = tasks.pop(0)
        task.end()
        reports.append(task.ended())
        # What the others write is stored only once one of them is the writer.
        for other in tasks:
            other.write(100)
        for other in tasks:
            other.wrote()
    return reports


def test_a_writer_that_ends_while_tasks_run(root: Path, receiver: Receiver, scale: Scale) -> None:
    """Case 6: another process takes the root over, and no row is lost or comes twice."""
    with Application(root, receiver, scale.config, MIXED, final_push=False) as application:
        for process in application.processes:
            process.write_on()
        for process in application.processes:
            wait_for_enough(process, scale)
        receiver.fail_always(HTTPStatus.SERVICE_UNAVAILABLE)
        application.parent.report()
        application.parent.end()
        parent = application.parent.ended()
        pushed = len(receiver.files())
        receiver.fail_always(None)
        reports = [*take_over(application, scale.rows), parent]
    _, missing = compare(receiver.files(), reports)
    assert missing == {}
    no_loss(reports)
    assert_last_values(receiver, reports)
    assert_producers(receiver, reports)
    assert_numbered(receiver)
    # What the first writer left came under its own run id.
    assert any(number > pushed for number in stored_of(receiver.pushes(), parent))
    assert len({push.run_id for push in receiver.pushes()}) > 1
    assert list(root.glob("*.duckdb*")) == []


def test_a_killed_writer(root: Path, receiver: Receiver, scale: Scale) -> None:
    """Case 7: another process takes the root over, with every row that was seen stored."""
    with Application(root, receiver, scale.config, SERIES) as application:
        for process in application.processes:
            process.write_on()
        receiver.fail_always(HTTPStatus.SERVICE_UNAVAILABLE)
        for process in application.processes:
            wait_for_enough(process, scale)
        parent = application.parent.kill()
        before = len(receiver.pushes())
        receiver.fail_always(None)
        reports = [*take_over(application, scale.rows), parent]
    received, _ = compare(receiver.files(), reports, at_most=True)
    for report in reports[:-1]:
        for table in SERIES:
            arrived = len(received.numbers[report.run_id, table])
            counters = report.table(table)
            # The writer may have stored rows, and died before it could say so.
            assert counters["stored"] <= arrived <= counters["accepted"]
            assert counters["accepted"] == counters["stored"] + counters["lost_store_failed"]
        seen = set(range(1, report.acknowledged + 1))
        assert seen <= received.positions[report.run_id]
    assert_numbered(receiver)
    assert stored_of(receiver.pushes()[before:], parent)
    assert list(root.glob("*.duckdb*")) == []
