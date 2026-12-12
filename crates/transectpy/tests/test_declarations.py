# Copyright 2026 Steven Cutting
"""Python row definitions, keys and tenant levels translate into core declarations."""

from __future__ import annotations

from typing import NotRequired, Required, TypedDict, assert_type, cast, get_type_hints

import pytest
import transectpy


class Key(TypedDict):
    """A required integer key."""

    number: int


class Row(TypedDict, total=False):
    """Optional fields can include None explicitly."""

    message: Required[str]
    amount: float
    extra: NotRequired[int | None]


class Scope(TypedDict):
    """Fields define tenant level order."""

    org: str
    env: str


class BadRow(TypedDict):
    """Required nullable columns do not fit."""

    data: str | None


class JsonRow(TypedDict):
    """Users can refer to the Json alias by its qualified name."""

    data: transectpy.Json


def test_declare_optional_columns_and_keyed_table() -> None:
    """Identical typed declarations keep their handle and support both write shapes."""
    owner = transectpy.Confluence()
    table = owner.time_series(Row, name="events", namespace="app", tenant=None)
    assert_type(table, transectpy.Table[Row])
    assert owner.time_series(Row, name="events", namespace="app", tenant=None) is table
    keyed = owner.keyed_state(Key, Row, name="settings", namespace="app", tenant=Scope)
    assert_type(keyed, transectpy.KeyedTable[Key, Row])
    fake = transectpy.Fake()
    with owner.establish(fake), owner.get_client(tenant={"org": "a", "env": "b"}) as client:
        client.write(table, Row(message="ok", extra=None))
        client.write(keyed, Key(number=2), Row(message="ok"))
    assert [record["outcome"] for record in fake.records] == ["accepted", "accepted"]


def test_required_nullable_column_is_refused() -> None:
    """A required nullable annotation raises DeclarationError when declared."""
    owner = transectpy.Confluence()
    with pytest.raises(transectpy.DeclarationError):
        owner.time_series(BadRow, name="bad", namespace="app", tenant=None)


def test_json_alias_resolves_with_get_type_hints() -> None:
    """A qualified Json alias resolves in an application module on its own."""
    assert "data" in get_type_hints(JsonRow)
    owner = transectpy.Confluence()
    owner.time_series(JsonRow, name="events", namespace="app", tenant=None)


class Empty(TypedDict):
    """A fieldless TypedDict."""


class FloatKey(TypedDict):
    """Floating keys are refused."""

    amount: float


class Mixed(TypedDict):
    """An unsupported column type."""

    data: tuple[int]


class NullableJson(TypedDict):
    """An explicitly nullable required Json still cannot hold an absent value."""

    data: transectpy.Json | None


class OtherScope(TypedDict):
    """The same level names in a different order."""

    env: str
    org: str


@pytest.mark.parametrize("invalid_row", [str, BadRow, Mixed, NullableJson])
def test_refuse_malformed_row_definitions(invalid_row: type[object]) -> None:
    """Unsupported Python annotations fail the declaration immediately."""
    owner = transectpy.Confluence()
    with pytest.raises(transectpy.DeclarationError):
        owner.time_series(invalid_row, name="events", namespace="app", tenant=None)


@pytest.mark.parametrize("invalid_key", [Empty, Row, JsonRow, FloatKey, Scope])
def test_refuse_key_and_value_declaration_conflicts(invalid_key: type[object]) -> None:
    """Keys are required, eligible, nonempty and disjoint from values."""
    owner = transectpy.Confluence()
    with pytest.raises(transectpy.DeclarationError):
        owner.keyed_state(invalid_key, Scope, name="settings", namespace="app", tenant=None)


@pytest.mark.parametrize("invalid_scope", [Empty, Key, Row, BadRow, str])
def test_scope_requires_required_text_fields(invalid_scope: type[object]) -> None:
    """A scope requires at least one level, each declared as required text."""
    owner = transectpy.Confluence()
    with pytest.raises(transectpy.DeclarationError):
        owner.time_series(Key, name="events", namespace="app", tenant=invalid_scope)


def test_redeclaration_preserves_component_and_scope_order() -> None:
    """Changing level order or the component changes the table definition."""
    owner = transectpy.Confluence()
    component = transectpy.Component("sensor", "1")
    owner.time_series(Key, name="events", namespace="app", tenant=Scope, component=component)
    with pytest.raises(transectpy.DeclarationError):
        owner.time_series(
            Key, name="events", namespace="app", tenant=OtherScope, component=component
        )
    with pytest.raises(transectpy.DeclarationError):
        owner.time_series(Key, name="events", namespace="app", tenant=Scope)


def test_required_fields_and_key_values_are_separate() -> None:
    """An unknown or absent column and moving a key into values refuse the write."""
    owner = transectpy.Confluence()
    table = owner.time_series(JsonRow, name="events", namespace="app", tenant=None)
    keyed = owner.keyed_state(Key, Row, name="settings", namespace="app", tenant=None)
    fake = transectpy.Fake()
    with owner.establish(fake), owner.get_client() as client:
        client.write(table, JsonRow(data=None))  # type: ignore[typeddict-item]  # Required JSON cannot be null.
        client.write(table, cast("JsonRow", {}))
        client.write(keyed, cast("Key", {}), cast("Row", {"number": 7, "message": "hi"}))
        client.write(keyed, cast("Key", {"number": 7, "message": "hi"}), cast("Row", {}))
    assert [r["outcome"] for r in fake.records] == ["rejected_invalid"] * 4
