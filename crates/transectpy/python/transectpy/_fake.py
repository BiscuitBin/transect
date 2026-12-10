# Copyright 2026 Steven Cutting
"""Keep unrepresentable Python inputs alongside their core fake record."""

from __future__ import annotations

import os
import threading
from typing import TYPE_CHECKING, TypeAlias, cast

if TYPE_CHECKING:
    from ._bridge import _CoreClient, _CoreFakeRecords, _CoreRun, _CoreTable
    from ._types import RecordedWrite
    from ._values import Tenant

_Fields: TypeAlias = dict[object, object] | None
_Inputs: TypeAlias = dict[int, tuple[object, object]]


def _fields(arg: object) -> _Fields:
    if not issubclass(type(arg), dict):
        return None
    fields = cast("dict[object, object]", arg)
    try:
        if type(fields) is dict:
            return fields.copy()
        # dict.copy(subclass) may call its keys() and __getitem__() methods
        # when its iterator differs from dict's iterator. Read its real entries.
        return dict(dict.items(fields))
    except Exception:  # noqa: BLE001 -- malformed key hashing can raise any host exception.
        # A key can become unhashable after it entered its dictionary. In that
        # case the original is the only dictionary that can represent this input.
        return fields


class Archive:
    """An immutable run identity with owned native and Python record storage."""

    def __init__(self, records: _CoreFakeRecords, inputs: _Inputs, lock: threading.RLock) -> None:
        """Keep a run's detached data accessible after context exit."""
        self.records = records
        self.inputs = inputs
        self.lock = lock

    def snapshot(self) -> list[RecordedWrite]:
        """Read arguments in native record order, copying each representable dictionary."""
        rows = self.records.snapshot()
        if rows:
            # An inherited native archive always returns an empty snapshot. In
            # a child we never enter a lock that a parent thread might hold.
            with self.lock:
                inputs = self.inputs.copy()
            for index, (key, values) in inputs.items():
                if index < len(rows):
                    rows[index]["key"] = _fields(key)
                    rows[index]["values"] = _fields(values)
        return rows


class Capture:
    """Pair rejected Python dictionaries with the run and index assigned by Rust."""

    def __init__(self) -> None:
        """Reserve no storage beyond the current run's malformed inputs."""
        self._origin = os.getpid()
        self._lock = threading.RLock()
        self._id: str | None = None
        self._inputs: _Inputs = {}

    def _for_run(self, run_id: str) -> _Inputs:
        # A handle can write as soon as Rust establishes a run, before Python
        # has received its guard. Both callers obtain the same buffer by id.
        if self._id != run_id:
            self._inputs = {}
            self._id = run_id
        return self._inputs

    def archive(self, guard: _CoreRun) -> Archive:
        """Attach the reporter to its native records and any early writes."""
        records = guard.archive
        if records is None:
            msg = "fake run has no record archive"
            raise RuntimeError(msg)
        with self._lock:
            return Archive(records, self._for_run(guard.id), self._lock)

    def finished(self, run_id: str) -> None:
        """Leave the host's Fake as the owner of its run's Python inputs."""
        if self._origin == os.getpid():
            with self._lock:
                if self._id == run_id:
                    self._inputs = {}
                    self._id = None

    def invalid(
        self,
        client: _CoreClient,
        table: _CoreTable | None,
        tenant: Tenant,
        inputs: tuple[object, object],
    ) -> str:
        """Report the write to Rust and preserve dictionaries only for a fake receipt."""
        if self._origin != os.getpid():
            return client.write_invalid(table, tenant)[0]
        with self._lock:
            outcome, receipt = client.write_invalid(table, tenant)
            if receipt is None:
                return outcome
            run_id, index = receipt
            captured = self._for_run(run_id)
            # A concurrent snapshot may see this write immediately. Keep its
            # arguments together with the receipt while making the owned copy.
            captured[index] = inputs
        key, values = inputs
        owned = (_fields(key), _fields(values))
        with self._lock:
            captured[index] = owned
        return outcome
