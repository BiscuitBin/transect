# Copyright 2026 Steven Cutting
"""Select the workload size for all five acceptance cases."""

import pytest

_SIGN_OFF = 100_000


def pytest_addoption(parser: pytest.Parser) -> None:
    """Opt into the eight-task sign-off workload."""
    parser.addoption("--sign-off", action="store_true", help="run 100,000 writes per task")


@pytest.fixture(params=[5_000, _SIGN_OFF], ids=["ci", "sign-off"])
def scale(request: pytest.FixtureRequest) -> int:
    """Exercise each scenario at the selected scale."""
    count = int(request.param)
    if (count == _SIGN_OFF) != request.config.getoption("--sign-off"):
        pytest.skip("run the other workload size separately with or without --sign-off")
    return count
