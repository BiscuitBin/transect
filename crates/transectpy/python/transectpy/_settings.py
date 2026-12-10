# Copyright 2026 Steven Cutting
"""Immutable arguments to a declaration or a production run."""

from __future__ import annotations

from dataclasses import dataclass
from enum import Enum, auto
from typing import TYPE_CHECKING

from ._bridge import _validate_config

if TYPE_CHECKING:
    from os import PathLike

    from ._bridge import _ProductionArgs


@dataclass(frozen=True, slots=True, kw_only=True)
class Config:
    """Queue and storage limits in bytes, row counts, and seconds.

    Durations accept finite int or float seconds, rounded to the nearest nanosecond.
    Each limit must be positive after rounding. Booleans are invalid for every limit.
    """

    queue_capacity: int = 10_000
    queue_byte_limit: int = 67_108_864
    max_row_size: int = 262_144
    file_max_age: float = 300.0
    file_max_size: int = 26_214_400
    sweep_interval: float = 5.0
    push_timeout: float = 30.0
    retry_initial_wait: float = 1.0
    retry_max_wait: float = 60.0
    shutdown_timeout: float = 2.0
    run_disk_limit: int = 104_857_600
    root_disk_limit: int = 1_048_576_000

    def __post_init__(self) -> None:
        """Validate these limits against the same rules used by the writer."""
        _validate_config(self)


@dataclass(frozen=True, slots=True)
class Component:
    """Library or application component responsible for a declaration."""

    name: str
    version: str | None = None


class _Detect(Enum):
    SYSTEM = auto()


@dataclass(frozen=True, slots=True)
class Producer:
    """Service identity. Omit host or pid for detection, or pass None to omit it."""

    service: str
    host: str | _Detect | None = _Detect.SYSTEM
    process: str | None = None
    pid: _Detect | None = _Detect.SYSTEM
    parent_run_id: str | None = None


@dataclass(frozen=True, slots=True)
class Production:
    """Write files under root and send them to the plain HTTP endpoint."""

    root: str | PathLike[str]
    endpoint: str
    producer: Producer
    sweep: bool = False
    final_push: bool | None = None

    def _arguments(self) -> _ProductionArgs:
        producer = self.producer
        if producer.pid is not None and producer.pid is not _Detect.SYSTEM:
            msg = "pid can be omitted to detect it, or set to None"
            raise ValueError(msg)
        detect_host = isinstance(producer.host, _Detect)
        identity = (
            producer.service,
            detect_host,
            None if isinstance(producer.host, _Detect) else producer.host,
            producer.process,
            producer.pid is _Detect.SYSTEM,
            producer.parent_run_id,
        )
        return self.root, self.endpoint, identity, self.sweep, self.final_push
