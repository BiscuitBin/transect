# Copyright 2026 Steven Cutting
"""Surface Declaring: making a confluence and declaring tables. Slice 1."""

from collections.abc import Callable
from datetime import datetime, timedelta
from typing import NotRequired, TypedDict

import pytest
from support import Event, Org, OrgProject, Setting, SettingKey
from transectpy import Component, Config, Confluence, DeclarationError, Fake, Json


class EveryType(TypedDict):
    """A column of each type, and an optional one."""

    flag: bool
    count: int
    ratio: float
    label: str
    blob: bytes
    at: datetime
    doc: Json
    note: NotRequired[str]


def test_defaults_are_the_documented_limits() -> None:
    """Config's defaults are the limits of decision 0013."""
    config = Config()
    assert (config.queue_capacity, config.max_row_size) == (10_000, 256 * 1024)
    assert config.queue_byte_limit == 64 * 1024 * 1024
    assert config.file_max_age == timedelta(minutes=5)
    assert config.file_max_size == 25 * 1024 * 1024
    assert config.push_timeout == timedelta(seconds=30)
    assert config.retry_initial_wait == timedelta(seconds=1)
    assert config.retry_max_wait == timedelta(seconds=60)
    assert config.shutdown_timeout == timedelta(seconds=2)
    assert config.run_disk_limit == 100 * 1024 * 1024
    assert config.root_disk_limit == 1_000 * 1024 * 1024


@pytest.mark.parametrize(
    "make",
    [
        lambda: Config(queue_capacity=0),
        lambda: Config(queue_byte_limit=0),
        lambda: Config(max_row_size=0),
        lambda: Config(file_max_size=0),
        lambda: Config(run_disk_limit=0),
        lambda: Config(root_disk_limit=0),
    ],
)
def test_a_size_below_one_is_refused(make: Callable[[], Config]) -> None:
    """CreateConfluence; Declaring.LoudFailure: no confluence is made with a bad limit."""
    with pytest.raises(ValueError, match="outside its bounds"):
        make()


def test_a_bool_is_not_an_int() -> None:
    """A setting of the wrong type is refused, and a ``bool`` is one."""
    with pytest.raises(TypeError):
        Config(queue_capacity=True)


@pytest.mark.parametrize("time", [timedelta(0), timedelta(seconds=-1), timedelta.min])
def test_a_time_that_is_not_positive_is_refused(time: timedelta) -> None:
    """CreateConfluence: every time is positive."""
    with pytest.raises(ValueError, match="the setting shutdown_timeout is outside its bounds"):
        Config(shutdown_timeout=time)


def test_the_queue_must_hold_two_of_the_largest_row() -> None:
    """queue_byte_limit below twice max_row_size is refused."""
    with pytest.raises(ValueError, match="queue_byte_limit"):
        Config(queue_byte_limit=1_000, max_row_size=501)


def test_the_longest_wait_is_not_below_the_first() -> None:
    """retry_max_wait below retry_initial_wait is refused."""
    with pytest.raises(ValueError, match="retry_max_wait"):
        Config(retry_initial_wait=timedelta(seconds=5), retry_max_wait=timedelta(seconds=1))


def test_every_column_type_is_declared_from_its_annotation(confluence: Confluence) -> None:
    """DeclareTable; ticket 38, "Row shape"."""
    table = confluence.time_series(EveryType, namespace="app", name="every_type", tenant=None)
    assert (table.namespace, table.name, table.component) == ("app", "every_type", None)


def test_redeclaring_the_same_table_gives_it_back(confluence: Confluence) -> None:
    """RedeclareIdenticalTable; RedeclarationReturnsTheSameTable."""
    first = confluence.time_series(Event, namespace="app", name="events", tenant=OrgProject)
    again = confluence.time_series(Event, namespace="app", name="events", tenant=OrgProject)
    assert again is first


def test_redeclaring_with_a_difference_is_refused(confluence: Confluence) -> None:
    """Another tenant or another component is a difference."""
    confluence.time_series(Event, namespace="app", name="events", tenant=OrgProject)
    with pytest.raises(DeclarationError):
        confluence.time_series(Event, namespace="app", name="events", tenant=Org)
    with pytest.raises(DeclarationError):
        confluence.time_series(
            Event, namespace="app", name="events", tenant=OrgProject, component=Component("lib")
        )


@pytest.mark.parametrize("name", ["", "Events", "9lives", "has-hyphen", "x" * 64])
def test_a_name_outside_the_grammar_is_refused(confluence: Confluence, name: str) -> None:
    """valid_name: [a-z][a-z0-9_]*, 1 to 63 characters."""
    with pytest.raises(DeclarationError):
        confluence.time_series(Event, namespace="app", name=name, tenant=None)


@pytest.mark.parametrize(
    "namespace", ["transect", "main", "temp", "system", "information_schema", "pg_catalog"]
)
def test_a_reserved_namespace_is_refused(confluence: Confluence, namespace: str) -> None:
    """Transect's own schema and DuckDB's are not for a host."""
    with pytest.raises(DeclarationError):
        confluence.time_series(Event, namespace=namespace, name="events", tenant=None)


def test_optional_with_none_on_a_required_field_is_refused(confluence: Confluence) -> None:
    """Ticket 38, "T | None": NotRequired makes a column optional; T | None alone is refused."""

    class Bad(TypedDict):
        note: str | None

    with pytest.raises(DeclarationError):
        confluence.time_series(Bad, namespace="app", name="bad", tenant=None)


def test_a_key_may_not_be_a_float_or_json(confluence: Confluence) -> None:
    """TableDefinition.has_valid_key."""

    class FloatKey(TypedDict):
        ratio: float

    with pytest.raises(DeclarationError):
        confluence.keyed_state(FloatKey, Setting, namespace="app", name="bad_key", tenant=None)


def test_a_tenant_level_may_not_share_a_columns_name(confluence: Confluence) -> None:
    """TableDefinition.has_valid_tenancy."""

    class Named(TypedDict):
        org: str

    with pytest.raises(DeclarationError):
        confluence.time_series(Named, namespace="app", name="clash", tenant=Org)


def test_a_malformed_component_is_refused(confluence: Confluence) -> None:
    """A component has a name of at least one byte."""
    with pytest.raises(DeclarationError):
        confluence.time_series(
            Event, namespace="app", name="events", tenant=None, component=Component("")
        )


def test_a_table_declared_during_a_run_is_usable_at_once(confluence: Confluence) -> None:
    """OpenCountersForLateTable."""
    with confluence.establish(Fake()) as run:
        late = confluence.keyed_state(
            SettingKey, Setting, namespace="app", name="late", tenant=None
        )
        with confluence.get_client() as client:
            client.write(late, {"key": "k"}, {"value": "v"})
        assert [w.outcome for w in run.recorded_writes] == ["accepted"]


def test_a_refused_declaration_during_a_run_still_raises(confluence: Confluence) -> None:
    """Open question 36, accepted for the MVP: every refused declaration fails loudly."""
    with confluence.establish(Fake()), pytest.raises(DeclarationError):
        confluence.time_series(Event, namespace="main", name="events", tenant=None)
