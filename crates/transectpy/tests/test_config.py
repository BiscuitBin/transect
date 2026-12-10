# Copyright 2026 Steven Cutting
"""Limits fail at Config construction, before a reporter or a confluence is needed."""

from dataclasses import FrozenInstanceError, asdict
from typing import cast

import pytest
from transectpy import Config

_COUNTS = (
    "queue_capacity",
    "queue_byte_limit",
    "max_row_size",
    "file_max_size",
    "run_disk_limit",
    "root_disk_limit",
)
_DURATIONS = (
    "file_max_age",
    "sweep_interval",
    "push_timeout",
    "retry_initial_wait",
    "retry_max_wait",
    "shutdown_timeout",
)


def test_specification_defaults() -> None:
    """Expose the same row, byte and second defaults as the core."""
    assert asdict(Config()) == {
        "queue_capacity": 10_000,
        "queue_byte_limit": 64 * 1024**2,
        "max_row_size": 256 * 1024,
        "file_max_size": 25 * 1024**2,
        "file_max_age": 300,
        "sweep_interval": 5,
        "push_timeout": 30,
        "retry_initial_wait": 1,
        "retry_max_wait": 60,
        "shutdown_timeout": 2,
        "run_disk_limit": 100 * 1024**2,
        "root_disk_limit": 1000 * 1024**2,
    }


@pytest.mark.parametrize("field", [*_COUNTS, *_DURATIONS])
@pytest.mark.parametrize("value", [0, -1])
def test_limits_must_be_positive(field: str, value: int) -> None:
    """Zero and negative integers fail with a value error."""
    with pytest.raises(ValueError, match=field):
        Config(**{field: value})


@pytest.mark.parametrize("field", [*_COUNTS, *_DURATIONS])
@pytest.mark.parametrize("value", [True, False, "1", None])
def test_limits_reject_non_numeric_and_boolean(field: str, value: object) -> None:
    """Wrong types fail even when Python would convert them to an integer."""
    with pytest.raises(TypeError):
        Config(**{field: cast("int", value)})


@pytest.mark.parametrize("field", _COUNTS)
def test_counts_reject_integer_valued_floats(field: str) -> None:
    """Python integers and floats have distinct contracts at the binding."""
    with pytest.raises(TypeError):
        Config(**{field: cast("int", 2.0)})


@pytest.mark.parametrize("invalid", [float("inf"), float("nan"), 1e-13, 1e50, 10**400])
def test_duration_has_to_fit_at_nanosecond_resolution(invalid: float) -> None:
    """A duration must be finite, representable, and positive after rounding."""
    with pytest.raises(ValueError, match="push_timeout"):
        Config(push_timeout=invalid)


def test_related_limits_and_fractional_seconds() -> None:
    """Queue bytes and retry bounds must be consistent with the other limits."""
    with pytest.raises(ValueError, match="queue_byte_limit"):
        Config(queue_byte_limit=9, max_row_size=5)
    with pytest.raises(ValueError, match="retry_max_wait"):
        Config(retry_max_wait=0.5)
    minimum = 0.05
    config = Config(
        queue_byte_limit=10, max_row_size=5, retry_initial_wait=minimum, retry_max_wait=0.1
    )
    assert config.retry_initial_wait == minimum
    with pytest.raises(FrozenInstanceError):
        config.queue_capacity = 1  # type: ignore[misc] # A frozen setting cannot be changed.
