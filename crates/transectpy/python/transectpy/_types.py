# Copyright 2026 Steven Cutting
"""Owned diagnostics and fake records. Instants are UTC microseconds since the epoch."""

from typing import Literal, TypedDict


class _DiscardCounters(TypedDict):
    discarded_not_established: int
    discarded_closing: int
    discarded_client_closed: int
    discarded_foreign_table: int


class _FailureCounts(TypedDict):
    rejected_queue_full: int
    rejected_oversize: int
    rejected_invalid: int
    lost_store_failed: int
    lost_shutdown: int
    lost_evicted: int
    discarded_writer_stopped: int
    lost_after_store: int
    tenant_dropped: int


class _TableCounters(TypedDict):
    accepted: int
    stored: int
    unattributed: int
    purged: int
    queued_now: int
    failures: _FailureCounts


class _ProductionDiagnostics(TypedDict):
    queued_now: int
    queue_capacity: int
    writer_status: Literal["running", "failing", "stopped"]
    local_database_size: int
    last_push_at: int | None
    push_status: Literal["ok", "failing"]
    push_failures: int
    unreadable_databases: int
    swept_rows_lost: int


class _RunSnapshot(TypedDict):
    run_id: str
    last_position: int
    stored_position: int
    confirmed_position: int
    oldest_queued_age: float | None
    last_store_at: int | None
    production: _ProductionDiagnostics | None
    tables: dict[tuple[str, str], _TableCounters]


class Diagnostics(TypedDict):
    """Lifetime discards and the most recent run, including after its end."""

    discards: _DiscardCounters
    run: _RunSnapshot | None


class _Component(TypedDict):
    name: str
    version: str | None


class RecordedWrite(TypedDict):
    """One fake observation with resolved tenancy and the core's write decision."""

    namespace: str | None
    table: str | None
    component: _Component | None
    key: dict[object, object] | None
    values: dict[object, object] | None
    tenant: dict[str, str]
    attribution: Literal["attributed", "unattributed", "untenanted"] | None
    tenant_dropped: bool
    outcome: Literal[
        "accepted",
        "rejected_invalid",
        "rejected_oversize",
        "rejected_queue_full",
        "discarded_not_established",
        "discarded_closing",
        "discarded_client_closed",
        "discarded_foreign_table",
        "discarded_writer_stopped",
    ]
