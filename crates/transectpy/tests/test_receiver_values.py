# Copyright 2026 Steven Cutting
"""Read the edge values of layout version 1 with the receiver's Python DuckDB."""

from __future__ import annotations

import struct
from datetime import datetime, timedelta, timezone
from typing import TYPE_CHECKING, TypedDict

import duckdb
import pytest
from receiver import Receiver
from transectpy import Confluence, Producer, Production

if TYPE_CHECKING:
    from pathlib import Path


class Sample(TypedDict):
    """Columns carried through the client, the wire and the receiver."""

    instant: datetime
    measure: float
    label: str


class Account(TypedDict):
    """A VARCHAR inside the tenant STRUCT."""

    account: str


def test_python_reads_finite_timestamp_extremes_and_infinities(tmp_path: Path) -> None:
    """Match the bundled DuckDB's finite endpoints and two infinite sentinels."""
    limits = [-(2**63), -(2**63) + 2, 2**63 - 2]
    path = tmp_path / "edges.duckdb"
    with duckdb.connect(str(path)) as db:
        db.execute("CREATE TABLE times(t TIMESTAMP)")
        db.executemany("INSERT INTO times VALUES (make_timestamp(?))", [(n,) for n in limits])
        for sentinel in (-(2**63) + 1, 2**63 - 1):
            with pytest.raises(duckdb.ConversionException, match="microseconds out of range"):
                db.execute("SELECT make_timestamp(?)", [sentinel])
        db.execute("INSERT INTO times VALUES ('-infinity'), ('infinity')")
    with duckdb.connect(str(path), read_only=True) as db:
        assert db.execute(
            "SELECT epoch_us(t) FROM times WHERE isfinite(t) ORDER BY 1"
        ).fetchall() == [(n,) for n in limits]
        assert db.execute("SELECT epoch_us(t) FROM times WHERE NOT isfinite(t)").fetchall() == [
            (None,),
            (None,),
        ]
        # DuckDB-Python returns the printed timestamp for finite years outside datetime's range.
        raw = db.execute("SELECT t, CAST(t AS VARCHAR) FROM times WHERE isfinite(t)").fetchall()
        assert all(isinstance(value, str) and value == printed for value, printed in raw)
        infinite = db.execute("SELECT t FROM times WHERE NOT isfinite(t) ORDER BY t").fetchall()
        assert [value.isoformat() for (value,) in infinite] == [
            "0001-01-01T00:00:00",
            "9999-12-31T23:59:59.999999",
        ]


def test_receiver_decodes_out_of_range_datetimes_negative_zero_and_nuls(tmp_path: Path) -> None:
    """UTC years 0 and 10000 can be written with aware Python datetimes."""
    first = datetime.min.replace(tzinfo=timezone(timedelta(hours=1)))
    last = datetime.max.replace(tzinfo=timezone(-timedelta(hours=1)))
    expected = [-62_135_600_400_000_000, 253_402_304_399_999_999]
    conf = Confluence()
    table = conf.time_series(Sample, namespace="ops", name="samples", tenant=Account)
    with Receiver(tmp_path / "received") as rx:
        reporter = Production(tmp_path / "root", rx.endpoint, Producer("clock"), final_push=True)
        with conf.establish(reporter) as run, conf.get_client(tenant={"account": "β\0z"}) as client:
            for instant in (first, last):
                client.write(table, Sample(instant=instant, measure=-0.0, label="a\0β"))
        file = rx.files[run.id, 1]
        rows = sorted(file.rows(), key=lambda row: row.position)
        assert [row.values["instant"] for row in rows] == expected
        for row in rows:
            measure = row.values["measure"]
            assert isinstance(measure, float)
            assert struct.pack(">d", measure) == bytes.fromhex("8000000000000000")
            assert row.values["label"] == "a\0β"
            assert row.tenant == {"account": "β\0z"}
        assert not rx.failures
        with duckdb.connect(str(file.path), read_only=True) as db:
            raw = db.execute(
                "SELECT instant FROM ops.samples ORDER BY _transect_position"
            ).fetchall()
            assert all(isinstance(value, str) for (value,) in raw)
