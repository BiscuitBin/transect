# Copyright 2026 Steven Cutting
"""Tenant paths on the handle and write preserve the distinctions of K1 through K7."""

from __future__ import annotations

from typing import TYPE_CHECKING, TypedDict, cast

import pytest
import transectpy

if TYPE_CHECKING:
    from collections.abc import Mapping


class Scope(TypedDict):
    """A tenant path in the table's declared order."""

    org: str
    env: str


class Owner(TypedDict):
    """A subset of the handle's bound path."""

    org: str


class Sample(TypedDict):
    """A time series observation."""

    count: int


def test_write_replaces_handle_tenant_and_uses_declared_order() -> None:
    """The same typed handle spans scoped tables with different levels and a tenant-free one."""
    conf = transectpy.Confluence()
    full = conf.time_series(Sample, namespace="app", name="full", tenant=Scope)
    org = conf.time_series(Sample, namespace="app", name="org", tenant=Owner)
    free = conf.time_series(Sample, namespace="app", name="free", tenant=None)
    fake = transectpy.Fake()
    bound: Scope = {"env": "Production", "org": " ACME\x00 "}
    with conf.establish(fake), conf.get_client(tenant=bound) as client:
        client.write(full, Sample(count=1))
        client.write(org, Sample(count=2))
        client.write(free, Sample(count=3))
        client.write(full, Sample(count=4), tenant={})
        client.write(full, Sample(count=5), tenant={"env": "other"})
    records = fake.records
    assert [record["attribution"] for record in records] == [
        "attributed",
        "attributed",
        "untenanted",
        "unattributed",
        "unattributed",
    ]
    assert list(records[0]["tenant"].items()) == [("org", " ACME\x00 "), ("env", "Production")]
    assert records[1]["tenant"] == {"org": " ACME\x00 "}
    assert all(not record["tenant"] for record in records[2:])
    assert all(not record["tenant_dropped"] for record in records)


@pytest.mark.parametrize(
    ("bad", "scoped", "dropped"),
    [
        ([("org", "ok")], "rejected_invalid", True),
        ({4: None}, "rejected_invalid", True),
        ({"\udfff": ""}, "rejected_invalid", True),
        ({"org": 42}, "rejected_invalid", True),
        ({"org": "\udfff"}, "rejected_invalid", True),
        ({"unused": 3}, "accepted", True),
        ({"unused": "\udfff"}, "accepted", True),
        ({"unused": None}, "accepted", False),
        ({"unused": ""}, "accepted", False),
        ({"org": None}, "accepted", False),
        ({"org": ""}, "accepted", False),
    ],
)
def test_invalid_tenant_shape_and_levels(bad: object, scoped: str, *, dropped: bool) -> None:
    """Only declared invalid levels reject a scoped write; invalid shapes affect the whole path."""
    conf = transectpy.Confluence()
    table = conf.time_series(Sample, namespace="app", name="scoped", tenant=Owner)
    free = conf.time_series(Sample, namespace="app", name="free", tenant=None)
    fake = transectpy.Fake()
    supplied = cast("Mapping[str, object]", bad)
    with conf.establish(fake), conf.get_client(tenant=supplied) as client:
        client.write(table, Sample(count=1))
        client.write(free, Sample(count=1))
        client.write(table, Sample(count=1), tenant=supplied)
        client.write(free, Sample(count=1), tenant=supplied)
    bound, free_bound, override, free_override = fake.records
    assert bound["outcome"] == scoped
    assert not bound["tenant_dropped"]
    assert free_bound["outcome"] == "accepted"
    assert not free_bound["tenant_dropped"]
    assert override["outcome"] == scoped
    assert override["tenant_dropped"] is (scoped == "accepted" and dropped)
    assert free_override["outcome"] == "accepted"
    assert free_override["tenant_dropped"] is dropped
