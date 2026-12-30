# Copyright 2026 Steven Cutting
"""What the client tells a host: the outcomes of writes, and the snapshot."""

from __future__ import annotations

from dataclasses import dataclass
from types import MappingProxyType
from typing import TYPE_CHECKING, Literal, TypeAlias, TypeVar, cast, final

from ._settings import Component

if TYPE_CHECKING:
    from collections.abc import Mapping, Sequence
    from datetime import datetime, timedelta

    from . import _bridge

_T = TypeVar("_T")

Attribution: TypeAlias = Literal["attributed", "unattributed", "untenanted"]
WriteOutcome: TypeAlias = Literal[
    "accepted",
    "rejected_invalid",
    "rejected_oversize",
    "rejected_queue_full",
    "discarded_closing",
    "discarded_client_closed",
    "discarded_foreign_table",
    "discarded_writer_stopped",
]
PushStatus: TypeAlias = Literal["ok", "failing"]
WriterStatus: TypeAlias = Literal["running", "failing", "stopped"]


def make(cls: type[_T], fields: Mapping[str, object]) -> _T:
    """Make an object that only the client makes, which so has no ``__init__``."""
    made = object.__new__(cls)
    vars(made).update(fields)
    return made


@final
@dataclass(frozen=True, eq=False, init=False, match_args=False)
class RecordedWrite:
    """What a fake reporter keeps for one write."""

    namespace: str
    name: str
    component: Component | None
    values: Mapping[str, object]
    outcome: WriteOutcome
    attribution: Attribution | None
    tenant: Mapping[str, str]
    tenant_dropped: bool


@dataclass(frozen=True, init=False, match_args=False)
class Run:
    """One establish."""

    id: str


@final
class FakeRun(Run):
    """A run of the fake reporter."""

    _handle: _bridge.Run
    _values: Mapping[int, Mapping[str, object]]

    @property
    def recorded_writes(self) -> Sequence[RecordedWrite]:
        """Every write made to a table while this run was in force, in the order made."""
        return tuple(
            make(RecordedWrite, _recorded(write, self._values.get(index, {})))
            for index, write in enumerate(self._handle.writes())
        )


def _recorded(write: dict[str, object], values: Mapping[str, object]) -> dict[str, object]:
    write["values"] = MappingProxyType(values)
    write["tenant"] = MappingProxyType(cast("dict[str, str]", write["tenant"]))
    component = cast("tuple[str, str | None] | None", write["component"])
    if component is not None:
        name, version = component
        write["component"] = Component(name, version=version)
    return write


@final
@dataclass(frozen=True, init=False, match_args=False)
class TableDiagnostics:
    """One table's counters within one run."""

    namespace: str
    name: str
    accepted: int
    stored: int
    unattributed: int
    tenant_dropped: int
    rejected_queue_full: int
    rejected_oversize: int
    rejected_invalid: int
    discarded_writer_stopped: int
    lost_store_failed: int
    lost_shutdown: int
    lost_after_store: int
    purged: int
    queued_now: int


@final
@dataclass(frozen=True, eq=False, init=False, match_args=False)
class RunDiagnostics:
    """The latest run, while it is in force and after it ends."""

    id: str
    role: Literal["writer", "sender", "electing"] | None
    last_position: int
    stored_position: int
    confirmed_position: int
    oldest_queued_age: timedelta | None
    last_store_at: datetime | None
    last_push_at: datetime | None
    push_status: PushStatus | None
    push_failures: int | None
    queued_now: int | None
    queue_capacity: int | None
    queued_bytes: int | None
    queue_byte_limit: int | None
    data_writer_status: WriterStatus | None
    local_database_size: int | None
    unreadable_databases: int | None
    swept_rows_lost: int | None
    tables: Mapping[tuple[str, str], TableDiagnostics]


@final
@dataclass(frozen=True, eq=False, init=False, match_args=False)
class Diagnostics:
    """A snapshot of what the client reports about itself."""

    discarded_not_established: int
    discarded_closing: int
    discarded_client_closed: int
    discarded_foreign_table: int
    run: RunDiagnostics | None


def diagnostics(snapshot: dict[str, object]) -> Diagnostics:
    """Make the public objects of a snapshot."""
    run = cast("dict[str, object] | None", snapshot["run"])
    if run is not None:
        tables = cast("dict[tuple[str, str], dict[str, object]]", run["tables"])
        run["tables"] = MappingProxyType(
            {
                (namespace, name): make(
                    TableDiagnostics, {"namespace": namespace, "name": name, **counts}
                )
                for (namespace, name), counts in tables.items()
            }
        )
        snapshot["run"] = make(RunDiagnostics, run)
    return make(Diagnostics, snapshot)
