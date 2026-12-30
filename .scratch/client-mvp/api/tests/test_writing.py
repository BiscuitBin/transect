"""Surface Writing: handles and every outcome of a write. Slice 1, with the fake reporter."""

from collections.abc import Iterator
from datetime import UTC, datetime, timedelta, timezone
from enum import IntEnum, StrEnum
from typing import NotRequired, TypedDict, cast

import pytest

from tests.conftest import Event, Org, OrgProject, Setting, SettingKey
from transectpy import Client, ClientClosedError, Config, Confluence, Fake, FakeRun, Json, KeyedTable, Scope, Table


class Typed(TypedDict):
    flag: NotRequired[bool]
    count: NotRequired[int]
    ratio: NotRequired[float]
    label: NotRequired[str]
    blob: NotRequired[bytes]
    at: NotRequired[datetime]
    doc: NotRequired[Json]


class Level(StrEnum):
    HIGH = "high"


class Small(IntEnum):
    ONE = 1


def outcomes(run: FakeRun) -> list[str]:
    return [write.outcome for write in run.recorded_writes]


def test_an_accepted_write_is_recorded_with_its_values(confluence: Confluence, fake: FakeRun, plain: Table[Event, None]) -> None:
    """AcceptRowOnFakeReporter; FakeReporterRecordsWrite."""
    with confluence.get_client() as client:
        client.write(plain, {"name": "n", "size": 1})
    (write,) = fake.recorded_writes
    assert (write.outcome, write.values, write.attribution) == ("accepted", {"name": "n", "size": 1}, "untenanted")


def test_a_write_with_no_run_is_discarded_and_counted(confluence: Confluence, plain: Table[Event, None]) -> None:
    """DiscardWriteWithoutRun: never established, and after an establish has ended."""
    with confluence.get_client() as client:
        client.write(plain, {"name": "n", "size": 1})
    with confluence.establish(Fake()):
        pass
    with confluence.get_client() as client:
        client.write(plain, {"name": "n", "size": 1})
    assert confluence.diagnostics().discarded_not_established == 2


def test_a_closed_handle_counts_then_raises_with_or_without_a_run(confluence: Confluence, plain: Table[Event, None]) -> None:
    """DiscardWriteThroughClosedHandleInPython (tickets 38 and 41)."""
    with confluence.get_client() as client:
        pass
    with pytest.raises(ClientClosedError):
        client.write(plain, {"name": "n", "size": 1})
    with confluence.establish(Fake()) as run, pytest.raises(ClientClosedError):
        client.write(plain, {"name": "n", "size": 1})
    assert confluence.diagnostics().discarded_client_closed == 2
    assert outcomes(run) == ["discarded_client_closed"]
    assert issubclass(ClientClosedError, RuntimeError)


def test_a_table_of_another_confluence_is_discarded(confluence: Confluence, fake: FakeRun) -> None:
    """DiscardWriteToForeignTable."""
    foreign = Confluence().time_series(Event, namespace="app", name="plain", tenant=None)
    with confluence.get_client() as client:
        client.write(foreign, {"name": "n", "size": 1})
    assert confluence.diagnostics().discarded_foreign_table == 1
    assert outcomes(fake) == ["discarded_foreign_table"]


def test_calls_a_checker_would_refuse_are_counted_not_raised(confluence: Confluence, fake: FakeRun, plain: Table[Event, None], settings: KeyedTable[SettingKey, Setting, Org]) -> None:
    """Ticket 41, "Wrong call": a write called wrongly shows only in a counter."""
    with confluence.get_client() as client:
        client.write("not a table", {"name": "n", "size": 1})  # type: ignore[call-overload]  # pyright: ignore[reportArgumentType, reportCallIssue]  # ty: ignore[no-matching-overload]
        client.write(plain, [("name", "n")])  # type: ignore[call-overload]  # pyright: ignore[reportArgumentType, reportCallIssue]  # ty: ignore[no-matching-overload]
        client.write(plain, {"name": "n", "size": 1}, {"value": "v"})  # type: ignore[call-overload]  # pyright: ignore[reportCallIssue]  # ty: ignore[no-matching-overload]
        client.write(settings, {"key": "k"})  # type: ignore[call-overload]  # pyright: ignore[reportCallIssue]  # ty: ignore[no-matching-overload]
        client.write()  # type: ignore[call-overload]  # pyright: ignore[reportCallIssue]  # ty: ignore[no-matching-overload]
    snapshot = confluence.diagnostics()
    assert snapshot.discarded_foreign_table == 2
    assert snapshot.run is not None
    assert snapshot.run.tables["app", "plain"].rejected_invalid == 2
    assert snapshot.run.tables["app", "settings"].rejected_invalid == 1


def test_python_still_raises_for_an_unknown_keyword(confluence: Confluence, fake: FakeRun, plain: Table[Event, None]) -> None:
    with confluence.get_client() as client, pytest.raises(TypeError):
        client.write(plain, {"name": "n", "size": 1}, tennant=None)  # type: ignore[call-arg]  # pyright: ignore[reportCallIssue]  # ty: ignore[no-matching-overload]


FITS: list[Typed] = [
        {"flag": True},
        {"count": 2**63 - 1},
        {"count": -(2**63)},
        {"count": Small.ONE},
        {"ratio": -0.0},
        {"label": Level.HIGH},
        {"label": "nul \x00 is valid"},
        {"blob": b"\x00\xff"},
        {"at": datetime(1969, 7, 20, tzinfo=UTC)},
        {"at": datetime(2026, 1, 1, 14, tzinfo=timezone(timedelta(hours=2)))},
        {"doc": {"a": [1, 2.5, "x", True, None, {"b": {}}]}},
        {"doc": "a string is a JSON value"},
        {},
]


@pytest.mark.parametrize("row", FITS)
def test_values_that_fit(confluence: Confluence, fake: FakeRun, row: Typed) -> None:
    """RefuseInvalidRow, by its other side: the value table of decision 0013, "Python"."""
    table = confluence.time_series(Typed, namespace="app", name="typed", tenant=None)
    with confluence.get_client() as client:
        client.write(table, row)
    assert outcomes(fake) == ["accepted"]


DOES_NOT_FIT: list[dict[str, object]] = [
        {"flag": 1},
        {"count": True},
        {"count": 3.0},
        {"count": 2**63},
        {"ratio": 1},
        {"ratio": float("nan")},
        {"ratio": float("inf")},
        {"label": b"bytes"},
        {"label": "\ud800"},
        {"blob": bytearray(b"x")},
        {"at": datetime(2026, 1, 1)},
        {"at": 1_700_000_000},
        {"doc": (1, 2)},
        {"doc": {1: "a key that is not a str"}},
        {"doc": float("nan")},
        {"unknown": 1},
]


@pytest.mark.parametrize("row", DOES_NOT_FIT)
def test_values_that_do_not_fit_drop_the_whole_write(confluence: Confluence, fake: FakeRun, row: dict[str, object]) -> None:
    """RefuseInvalidRow: nothing is converted, and nothing raises."""
    table = confluence.time_series(Typed, namespace="app", name="typed", tenant=None)
    with confluence.get_client() as client:
        client.write(table, row)  # type: ignore[call-overload]  # pyright: ignore[reportArgumentType, reportCallIssue]  # ty: ignore[no-matching-overload]
    assert outcomes(fake) == ["rejected_invalid"]


def test_none_in_an_optional_column_is_leaving_it_out(confluence: Confluence, fake: FakeRun) -> None:
    table = confluence.time_series(Typed, namespace="app", name="typed", tenant=None)
    with confluence.get_client() as client:
        client.write(table, {"label": None})  # type: ignore[call-overload]  # pyright: ignore[reportArgumentType, reportCallIssue]  # ty: ignore[invalid-argument-type, no-matching-overload]
    assert outcomes(fake) == ["accepted"]


def test_a_time_is_kept_as_its_instant_and_cut_to_the_microsecond(confluence: Confluence, fake: FakeRun) -> None:
    """Ticket 41, "Keep microseconds"."""
    table = confluence.time_series(Typed, namespace="app", name="typed", tenant=None)
    with confluence.get_client() as client:
        client.write(table, {"at": datetime(2026, 1, 1, 14, tzinfo=timezone(timedelta(hours=2)))})
    assert fake.recorded_writes[0].values["at"] == datetime(2026, 1, 1, 12, tzinfo=UTC)


def test_a_row_at_the_size_limit_is_accepted_and_one_byte_more_is_not(fake_small: tuple[Confluence, FakeRun]) -> None:
    """RefuseOversizeRow: text counts as its UTF-8 bytes, an integer as 8."""
    confluence, run = fake_small
    table = confluence.time_series(Event, namespace="app", name="plain", tenant=None)
    with confluence.get_client() as client:
        client.write(table, {"name": "x" * (1_024 - 8), "size": 1})
        client.write(table, {"name": "x" * (1_024 - 7), "size": 1})
    assert outcomes(run) == ["accepted", "rejected_oversize"]


@pytest.fixture
def fake_small(small: Config) -> Iterator[tuple[Confluence, FakeRun]]:
    confluence = Confluence(small)
    with confluence.establish(Fake()) as run:
        yield confluence, run


def test_the_fake_reporter_has_no_queue_limit(fake_small: tuple[Confluence, FakeRun]) -> None:
    """AcceptRowOnFakeReporter: a test that needs every submitted row uses the fake."""
    confluence, run = fake_small
    table = confluence.time_series(Event, namespace="app", name="plain", tenant=None)
    with confluence.get_client() as client:
        for size in range(50):
            client.write(table, {"name": "n", "size": size})
    assert outcomes(run) == ["accepted"] * 50


# Tenants ------------------------------------------------------------------------------


def test_the_handles_tenant_attributes_the_row_in_declared_order(confluence: Confluence, fake: FakeRun, events: Table[Event, OrgProject], org_project: Scope[OrgProject]) -> None:
    """AcceptRow; resolve_tenant: the table's declared order, not the dict's."""
    with confluence.get_client(org_project, {"project": "p", "org": "o"}) as client:
        client.write(events, {"name": "n", "size": 1})
    (write,) = fake.recorded_writes
    assert write.attribution == "attributed"
    assert list(write.tenant.items()) == [("org", "o"), ("project", "p")]


class OrgProjectRegion(TypedDict):
    org: str
    project: str
    region: str


def test_one_handle_serves_tables_with_different_levels(confluence: Confluence, fake: FakeRun, events: Table[Event, OrgProject], settings: KeyedTable[SettingKey, Setting, Org], plain: Table[Event, None]) -> None:
    """Ticket 38: extra levels on the handle are ignored and not counted."""
    wide = confluence.scope(OrgProjectRegion)
    with confluence.get_client(wide, {"org": "o", "project": "p", "region": "eu"}) as client:
        client.write(events, {"name": "n", "size": 1})
        client.write(settings, {"key": "k"}, {"value": "v"})
        client.write(plain, {"name": "n", "size": 1})
    assert [dict(w.tenant) for w in fake.recorded_writes] == [{"org": "o", "project": "p"}, {"org": "o"}, {}]
    assert [w.attribution for w in fake.recorded_writes] == ["attributed", "attributed", "untenanted"]
    assert not any(w.tenant_dropped for w in fake.recorded_writes)


MISSING_A_LEVEL: list[dict[str, object] | None] = [None, {}, {"org": "o"}, {"org": "o", "project": ""}, {"org": "o", "project": None}]


@pytest.mark.parametrize("tenant", MISSING_A_LEVEL)
def test_a_missing_level_keeps_the_row_unattributed(confluence: Confluence, fake: FakeRun, events: Table[Event, OrgProject], org_project: Scope[OrgProject], tenant: dict[str, object] | None) -> None:
    """A type checker reports each of these tenants, so the test hides them from it with a cast."""
    handle = cast("Client[OrgProject]", confluence.get_client()) if tenant is None else confluence.get_client(org_project, cast("OrgProject", tenant))
    with handle as client:
        client.write(events, {"name": "n", "size": 1})
    (write,) = fake.recorded_writes
    assert (write.outcome, write.attribution, dict(write.tenant)) == ("accepted", "unattributed", {})
    run = confluence.diagnostics().run
    assert run is not None and run.tables["app", "events"].unattributed == 1


def test_a_tenant_on_the_write_replaces_the_handles_whole_tenant(confluence: Confluence, fake: FakeRun, events: Table[Event, OrgProject], org_project: Scope[OrgProject]) -> None:
    """Ticket 38, K4."""
    row: Event = {"name": "n", "size": 1}
    with confluence.get_client(org_project, {"org": "o", "project": "p"}) as client:
        client.write(events, row, tenant={"org": "other", "project": "q"})
    assert dict(fake.recorded_writes[0].tenant) == {"org": "other", "project": "q"}


def test_an_extra_level_on_the_write_is_dropped_and_counted(confluence: Confluence, fake: FakeRun, plain: Table[Event, None]) -> None:
    """Ticket 38, K5: the row is kept without it."""
    row: Event = {"name": "n", "size": 1}
    with confluence.get_client() as client:
        client.write(plain, row, tenant={"org": "o"})  # type: ignore[arg-type]  # pyright: ignore[reportCallIssue]  # ty: ignore[no-matching-overload]
    (write,) = fake.recorded_writes
    assert (write.outcome, write.attribution, write.tenant_dropped) == ("accepted", "untenanted", True)
    run = confluence.diagnostics().run
    assert run is not None and run.tables["app", "plain"].tenant_dropped == 1


def test_a_level_value_that_is_not_text_refuses_the_row(confluence: Confluence, fake: FakeRun, events: Table[Event, OrgProject], org_project: Scope[OrgProject]) -> None:
    """Table.tenant_is_invalid."""
    with confluence.get_client(org_project, cast("OrgProject", {"org": 42, "project": "p"})) as client:
        client.write(events, {"name": "n", "size": 1})
    assert outcomes(fake) == ["rejected_invalid"]


# Keyed state ----------------------------------------------------------------------------


def test_a_keyed_write_records_key_and_values_together(confluence: Confluence, fake: FakeRun, settings: KeyedTable[SettingKey, Setting, Org], org: Scope[Org]) -> None:
    with confluence.get_client(org, {"org": "o"}) as client:
        client.write(settings, {"key": "theme"}, {"value": "dark"})
        client.write(settings, {"key": "theme"}, {"value": "light"})
    assert [w.values for w in fake.recorded_writes] == [{"key": "theme", "value": "dark"}, {"key": "theme", "value": "light"}]


def test_a_column_in_the_wrong_dict_refuses_the_write(confluence: Confluence, fake: FakeRun, settings: KeyedTable[SettingKey, Setting, Org], org: Scope[Org]) -> None:
    """Ticket 38, item 19 (Derived): each dict holds only its own columns."""
    with confluence.get_client(org, {"org": "o"}) as client:
        client.write(settings, {"key": "theme", "value": "dark"}, {})  # type: ignore[call-overload]  # pyright: ignore[reportArgumentType, reportCallIssue]  # ty: ignore[no-matching-overload]
    assert outcomes(fake) == ["rejected_invalid"]


def test_there_is_no_way_to_delete_an_entry() -> None:
    """KeyedEntriesAreOnlyReplaced."""
    assert not any(name.startswith(("delete", "remove")) for name in dir(KeyedTable))
