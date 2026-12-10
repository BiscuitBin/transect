# Copyright 2026 Steven Cutting
"""Host arguments retain their discard precedence and fake record identity."""

from typing import TypedDict, cast

import pytest
import transectpy


class Row(TypedDict):
    """One sample for a write to a foreign or missing table."""

    n: int


class NonTable:
    """A proxy can refuse attribute lookup without changing its real type."""

    def __getattribute__(self, name: str) -> object:
        """Expose ordinary attributes while refusing the virtual class."""
        if name == "__class__":
            msg = "proxy has no table identity"
            raise RuntimeError(msg)
        return object.__getattribute__(self, name)


def test_non_table_and_foreign_table_discards_on_a_fake() -> None:
    """Idle and closed discards precede ownership checks, even without a table."""
    owner = transectpy.Confluence()
    other = transectpy.Confluence()
    foreign = other.time_series(
        Row, namespace="app", name="foreign", tenant=None, component=transectpy.Component("lib")
    )
    non_table = cast("transectpy.Table[Row]", NonTable())
    fake = transectpy.Fake()
    with owner.get_client() as client:
        client.write(non_table, Row(n=1))
        with owner.establish(fake):
            client.write(non_table, Row(n=2))
            client.write(foreign, Row(n=3))
    non_table_record, foreign_record = fake.records
    assert non_table_record["outcome"] == "discarded_foreign_table"
    assert non_table_record["table"] is None
    assert foreign_record["outcome"] == "discarded_foreign_table"
    assert foreign_record["table"] == "foreign"
    assert foreign_record["values"] == {"n": 3}
    assert foreign_record["component"] == {"name": "lib", "version": None}
    with owner.establish(fake), pytest.raises(transectpy.ClientClosedError):
        client.write(non_table, Row(n=4))
    assert fake.records[0]["outcome"] == "discarded_client_closed"
    assert fake.records[0]["table"] is None
    assert owner.diagnostics()["discards"] == {
        "discarded_not_established": 1,
        "discarded_foreign_table": 2,
        "discarded_client_closed": 1,
        "discarded_closing": 0,
    }
