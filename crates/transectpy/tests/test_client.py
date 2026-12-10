# Copyright 2026 Steven Cutting
"""The installed binding follows a run from declaration through diagnostics."""

from typing import TypedDict, cast

import pytest
import transectpy


class Reading(TypedDict):
    """A measurement with a required integer value."""

    count: int


def test_fake_records_write_and_component() -> None:
    """A write is visible on its reporter before and after the run ends."""
    confluence = transectpy.Confluence()
    table = confluence.time_series(
        Reading, namespace="app", name="readings", tenant=None, component=transectpy.Component("io")
    )
    fake = transectpy.Fake()
    with confluence.establish(fake) as run, confluence.get_client() as client:
        client.write(table, Reading(count=5))
        assert fake.records[0]["values"] == {"count": 5}
    snapshot = confluence.diagnostics()["run"]
    assert snapshot is not None
    assert snapshot["run_id"] == run.id
    assert snapshot["tables"]["app", "readings"]["accepted"] == 1
    assert fake.records[0]["component"] == {"name": "io", "version": None}


class WrongRow(TypedDict):
    """A typed row whose count has the wrong type."""

    count: str


def test_strict_typing_and_runtime_both_reject_wrong_rows() -> None:
    """Unused-ignore checking also catches any weakening of the canonical overloads."""
    owner = transectpy.Confluence()
    table = owner.time_series(Reading, namespace="app", name="series", tenant=None)
    keyed = owner.keyed_state(Reading, ValueRow, namespace="app", name="state", tenant=None)
    fake = transectpy.Fake()
    with owner.establish(fake), owner.get_client() as client:
        client.write(table, WrongRow(count="bad"))  # type: ignore[misc] # Mismatched row.
        client.write(keyed, WrongRow(count="bad"), ValueRow(value=7))  # type: ignore[misc] # Key.
        client.write(keyed, Reading(count=7), WrongRow(count="bad"))  # type: ignore[misc] # Value.
    assert [r["outcome"] for r in fake.records] == ["rejected_invalid"] * 3


class ValueRow(TypedDict):
    """A keyed table's value shape, distinct from the key."""

    value: int


def test_contexts_unwind_and_next_run_starts_at_zero() -> None:
    """The host's exception propagates, releases the run, and leaves readable diagnostics."""
    owner = transectpy.Confluence()
    fake = transectpy.Fake()
    table = owner.time_series(Reading, namespace="app", name="readings", tenant=None)
    assert owner.diagnostics()["run"] is None
    assert not fake.records
    with pytest.raises(RuntimeError, match="host block"), owner.establish(fake) as first:  # noqa: PT012 -- exercise unwinding both real context managers.
        with owner.get_client() as handle:
            handle.write(table, Reading(count=1))
        msg = "host block"
        raise RuntimeError(msg)
    before = fake.records
    with owner.establish(fake) as second:
        assert first.id != second.id
        assert fake.records == []
        with pytest.raises(transectpy.ClientClosedError, match="closed"):
            handle.write(table, Reading(count=2))
        with pytest.raises(RuntimeError, match="established"), owner.establish(fake):
            pytest.fail("a second run was established")
    assert before[0]["outcome"] == "accepted"
    assert fake.records[0]["outcome"] == "discarded_client_closed"
    snapshot = owner.diagnostics()["run"]
    assert snapshot is not None
    assert snapshot["tables"]["app", "readings"]["accepted"] == 0


def test_required_declaration_arguments_and_closed_reporter_set() -> None:
    """The public entry points enforce the required tenant and the two reporter shapes."""
    owner = transectpy.Confluence()
    with pytest.raises(TypeError, match="tenant"):
        owner.time_series(Reading, namespace="app", name="x")  # type: ignore[call-arg] # Required.
    with pytest.raises(transectpy.DeclarationError, match="TypedDict"):
        owner.keyed_state(
            cast("type[Reading]", None), ValueRow, namespace="app", name="x", tenant=None
        )
    with pytest.raises(TypeError, match="unexpected keyword"):
        transectpy.Fake(sweep=True)  # type: ignore[call-arg] # No production settings on Fake.
    with pytest.raises(TypeError, match="reporter"), owner.establish(cast("transectpy.Fake", 2)):
        pytest.fail("unexpected reporter accepted")


def test_fake_preserves_rejected_arguments_and_archives_across_runs() -> None:
    """An invalid Python value remains available for diagnosing its rejected write."""
    owner = transectpy.Confluence()
    table = owner.time_series(Reading, namespace="app", name="rows", tenant=None)
    keyed = owner.keyed_state(Reading, ValueRow, namespace="app", name="slots", tenant=None)
    first, second = transectpy.Fake(), transectpy.Fake()
    invalid = {"count": "wrong type"}
    with owner.get_client() as handle:
        with owner.establish(first):
            handle.write(table, cast("Reading", invalid))
            invalid.clear()
            assert first.records[0]["values"] == {"count": "wrong type"}
        with owner.establish(second):
            handle.write(keyed, Reading(count=7), cast("ValueRow", {"value": "invalid"}))
            assert second.records[0]["key"] == {"count": 7}
            assert second.records[0]["values"] == {"value": "invalid"}
    assert first.records[0]["values"] == {"count": "wrong type"}


def test_equal_string_subclasses_cannot_alias_table_handles() -> None:
    """Python cache identity uses the same exact text as the core registry."""

    class Name(str):
        __slots__ = ()
        __hash__ = None  # type: ignore[assignment] # Python permits unhashable strings.

    owner = transectpy.Confluence()
    one = owner.time_series(Reading, namespace=Name("jobs"), name=Name("one"), tenant=None)
    assert one is owner.time_series(Reading, namespace="jobs", name="one", tenant=None)
