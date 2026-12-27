# Copyright 2026 Steven Cutting
"""Surface FakeReporterRecords: what a test reads from a fake run. Slice 1."""

import inspect

import pytest
from support import Event, OrgProject
from transectpy import Component, Confluence, Fake, FakeRun, Scope, Table


def test_a_record_names_its_table_and_component(confluence: Confluence, fake: FakeRun) -> None:
    """FakeReporterRecords: the table as it was declared. Nobody can change a record."""
    table = confluence.time_series(
        Event,
        namespace="lib",
        name="calls",
        tenant=None,
        component=Component("acme_http", version="2.3.1"),
    )
    with confluence.get_client() as client:
        client.write(table, {"name": "n", "size": 1})
    (write,) = fake.recorded_writes
    assert (write.namespace, write.name) == ("lib", "calls")
    with pytest.raises(TypeError):
        write.values["size"] = 2  # type: ignore[index]  # pyright: ignore[reportIndexIssue]
    with pytest.raises(TypeError):
        write.tenant["org"] = "o"  # type: ignore[index]  # pyright: ignore[reportIndexIssue]
    assert write.component is not None
    assert (write.component.name, write.component.version) == ("acme_http", "2.3.1")


def test_records_keep_the_order_of_the_writes(
    confluence: Confluence, fake: FakeRun, plain: Table[Event, None]
) -> None:
    """FakeReporterRecords: the order of the calls."""
    with confluence.get_client() as client:
        for size in range(5):
            client.write(plain, {"name": "n", "size": size})
    assert [w.values["size"] for w in fake.recorded_writes] == [0, 1, 2, 3, 4]


def test_a_write_that_was_not_accepted_has_no_attribution(
    confluence: Confluence,
    fake: FakeRun,
    events: Table[Event, OrgProject],
    org_project: Scope[OrgProject],
) -> None:
    """Nothing is resolved for a refused row."""
    with confluence.get_client(org_project, {"org": "o", "project": "p"}) as client:
        client.write(events, {"name": "n"})  # type: ignore[call-overload]  # pyright: ignore[reportArgumentType, reportCallIssue]
    (write,) = fake.recorded_writes
    assert (write.outcome, write.attribution, dict(write.tenant), write.tenant_dropped) == (
        "rejected_invalid",
        None,
        {},
        False,
    )


def test_each_fake_run_keeps_its_own_records(
    confluence: Confluence, plain: Table[Event, None]
) -> None:
    """The records belong to the run, and stay readable after its block ends."""
    with confluence.establish(Fake()) as first, confluence.get_client() as client:
        client.write(plain, {"name": "first", "size": 1})
    with confluence.establish(Fake()) as second, confluence.get_client() as client:
        client.write(plain, {"name": "second", "size": 2})
    assert [w.values["name"] for w in first.recorded_writes] == ["first"]
    assert [w.values["name"] for w in second.recorded_writes] == ["second"]


def test_a_fake_reporter_takes_no_setting() -> None:
    """Establishing.LoudFailure: a fake reporter given a root, endpoint or producer is an error."""
    assert list(inspect.signature(Fake).parameters) == []
