"""Scene: an application's own tests, with the fake reporter.

The fake reporter stores and pushes nothing. It checks every write as production does and
records what became of it, so a test asserts on rows without a disk or a receiver.
"""

from collections.abc import Iterator
from datetime import UTC, datetime

import pytest

from scenes.keyed_state import record_progress
from scenes.tables import confluence, heartbeats, org_only, org_project, task_events
from transectpy import ClientClosedError, Fake, FakeRun


@pytest.fixture
def transect() -> Iterator[FakeRun]:
    with confluence.establish(Fake()) as run:
        yield run


def test_progress_is_recorded(transect: FakeRun) -> None:
    record_progress("job-7", done=3, total=4)

    first, last = transect.recorded_writes
    assert first.outcome == "accepted"
    assert (first.namespace, first.name) == ("jobs", "job_state")
    assert first.values == {"job_id": "job-7", "status": "running", "progress": 0.75}
    assert first.attribution == "attributed"
    assert first.tenant == {"org": "acme", "project": "billing"}
    assert last.values["status"] == "done"


def test_a_row_that_does_not_fit_is_counted_not_raised(transect: FakeRun) -> None:
    with confluence.get_client(org_project, {"org": "acme", "project": "billing"}) as client:
        client.write(
            task_events,
            {"task": "t", "event": "start", "at": datetime(2026, 1, 1), "attempt": 1},  # a naive time
        )

    (write,) = transect.recorded_writes
    assert write.outcome == "rejected_invalid"
    run = confluence.diagnostics().run
    assert run is not None
    assert run.tables["jobs", "task_events"].rejected_invalid == 1


def test_a_missing_tenant_level_is_kept_and_marked(transect: FakeRun) -> None:
    with confluence.get_client(org_only, {"org": "acme"}) as client:
        # A type checker reports this write: the handle's tenant has no `project`, and the
        # table declares one. The test shows what happens when it runs all the same.
        client.write(task_events, {"task": "t", "event": "start", "at": datetime.now(UTC), "attempt": 1})  # type: ignore[call-overload]  # pyright: ignore[reportCallIssue]  # ty: ignore[no-matching-overload]

    (write,) = transect.recorded_writes
    assert write.outcome == "accepted"
    assert write.attribution == "unattributed"
    assert write.tenant == {}


def test_a_closed_handle_raises(transect: FakeRun) -> None:
    with confluence.get_client() as client:
        pass

    with pytest.raises(ClientClosedError):
        client.write(heartbeats, {"role": "parent", "rss_bytes": 1})

    assert confluence.diagnostics().discarded_client_closed == 1
    assert transect.recorded_writes[0].outcome == "discarded_client_closed"
