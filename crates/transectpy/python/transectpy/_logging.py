# Copyright 2026 Steven Cutting
"""Give the client's log records to the host's logging, on Python's threads only."""

from __future__ import annotations

import logging
import threading
from contextlib import suppress
from typing import TYPE_CHECKING, Final, Literal, TypeAlias, TypedDict

if TYPE_CHECKING:
    from collections.abc import Sequence

    from ._bridge import HostLog

LOGGER_NAME: Final = "transectpy"

FailureKind: TypeAlias = Literal[
    "queue_full",
    "oversize",
    "invalid",
    "store_failed",
    "shutdown",
    "writer_stopped",
    "after_store",
    "tenant_dropped",
]
LogPhase: TypeAlias = Literal["onset", "total"]


class TableFailureLog(TypedDict):
    """The first loss of a kind for a table, and its total at the end."""

    transect_event: Literal["table_failure"]
    transect_run_id: str
    transect_namespace: str
    transect_table: str
    transect_kind: FailureKind
    transect_phase: LogPhase
    transect_count: int


class SweptFileLog(TypedDict):
    """Rows of another run that were lost with a file this run deleted unconfirmed."""

    transect_event: Literal["swept_file_lost"]
    transect_run_id: str
    transect_source_run_id: str
    transect_tables: Sequence[str]
    transect_rows_lost: int


class UnreadableFileLog(TypedDict):
    """A database file that could not be opened."""

    transect_event: Literal["unreadable_file"]
    transect_run_id: str
    transect_source_run_id: str
    transect_file_number: int
    transect_reason: str


class RefusedFileLog(TypedDict):
    """A pushed file the receiver refused for good."""

    transect_event: Literal["refused_file"]
    transect_run_id: str
    transect_source_run_id: str
    transect_file_number: int
    transect_reason: str


class FailedPushLog(TypedDict):
    """The first failed push of a run, and the total when the run ends."""

    transect_event: Literal["failed_push"]
    transect_run_id: str
    transect_phase: LogPhase
    transect_count: int


class FailedDeleteLog(TypedDict):
    """The first failed delete of a run, and the total when the run ends."""

    transect_event: Literal["failed_delete"]
    transect_run_id: str
    transect_phase: LogPhase
    transect_count: int


class BrokenConnectionLog(TypedDict):
    """Two runs on a root did not understand each other, or the writer has no socket."""

    transect_event: Literal["broken_connection"]
    transect_run_id: str
    transect_reason: str


def deliver(
    records: list[tuple[str, dict[str, object]]], dropped: type[BaseException] = Exception
) -> None:
    """Log each record. What a host's own handler raises stays out of the host's work."""
    for message, fields in records:
        with suppress(dropped):
            logging.getLogger(LOGGER_NAME).warning(message, extra=fields)


class Delivery:
    """The thread that logs what happens away from the host's own threads."""

    def __init__(self, log: HostLog) -> None:
        """Start it, for the length of one production run."""
        self._log = log
        self._ended = threading.Event()
        self._thread = threading.Thread(target=self._deliver, name="transectpy-log", daemon=True)
        self._thread.start()

    def _deliver(self) -> None:
        # On this thread not even a ``SystemExit`` has anybody to reach.
        while not self._ended.is_set():
            deliver(self._log.wait(), BaseException)
        deliver(self._log.take(), BaseException)

    def end(self, timeout: float) -> None:
        """Log what is left, and wait at most ``timeout`` seconds for a handler."""
        self._ended.set()
        self._log.wake()
        self._thread.join(min(timeout, threading.TIMEOUT_MAX))
