# Copyright 2026 Steven Cutting
"""What a host gives the client: limits, a component, a producer and a reporter."""

from __future__ import annotations

from dataclasses import KW_ONLY, dataclass, fields
from datetime import timedelta
from enum import Enum
from typing import TYPE_CHECKING, Final, Literal, final

from ._bridge import check_config

if TYPE_CHECKING:
    from os import PathLike


@final
@dataclass(frozen=True, kw_only=True, match_args=False)
class Config:
    """The limits of one confluence. Every one has a default."""

    queue_capacity: int = 10_000
    queue_byte_limit: int = 67_108_864
    max_row_size: int = 262_144
    file_max_age: timedelta = timedelta(minutes=5)
    file_max_size: int = 26_214_400
    push_timeout: timedelta = timedelta(seconds=30)
    retry_initial_wait: timedelta = timedelta(seconds=1)
    retry_max_wait: timedelta = timedelta(seconds=60)
    shutdown_timeout: timedelta = timedelta(seconds=2)
    run_disk_limit: int = 104_857_600
    root_disk_limit: int = 1_048_576_000

    def __post_init__(self) -> None:
        """Raise for a value of the wrong type, and then for one outside its bounds."""
        for field in fields(self):
            default: object = field.default
            expected = type(default)
            value = getattr(self, field.name)
            if not isinstance(value, expected) or isinstance(value, bool):
                msg = f"{field.name} must be {expected.__name__}, not {type(value).__name__}"
                raise TypeError(msg)
        check_config(self)


@final
@dataclass(frozen=True, match_args=False)
class Component:
    """The library or component that declares a table."""

    name: str
    _: KW_ONLY
    version: str | None = None


class _Detect(Enum):
    DETECT = "detect"


DETECT: Final = _Detect.DETECT


@final
@dataclass(frozen=True, match_args=False)
class Producer:
    """Who produced a production run's rows. Establish checks it."""

    service: str
    _: KW_ONLY
    host: str | Literal[_Detect.DETECT] | None = DETECT
    process: str | None = None
    include_pid: bool = True
    parent_run_id: str | None = None


@final
class Production:
    """The production reporter. Establish checks it."""

    def __init__(
        self,
        *,
        root: str | PathLike[str],
        endpoint: str,
        producer: Producer,
        final_push: bool = True,
    ) -> None:
        """Keep the settings as they are given."""
        self._settings = ((root, endpoint), producer, final_push)


@final
class Fake:
    """The fake reporter. It takes no setting."""

    def __init__(self) -> None:
        """Make a reporter that stores and pushes nothing."""
