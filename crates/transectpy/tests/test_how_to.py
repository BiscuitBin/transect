# Copyright 2026 Steven Cutting
"""The examples of the page that shows how to use the client, run as a reader would."""

import os
import re
import signal
import subprocess
import sys
from collections.abc import Sequence
from pathlib import Path

import pytest
from receiver import Receiver
from support import until

PAGE = Path(__file__).parents[3] / "docs/how-to/use-the-python-client.md"


def blocks(language: str) -> Sequence[str]:
    """Give what the page shows in one language, in order."""
    return re.findall(rf"^```{language}\n(.*?)^```$", PAGE.read_text(), re.DOTALL | re.MULTILINE)


@pytest.fixture
def application(tmp_path: Path) -> Path:
    """Save each example in one folder, under the name in its first line."""
    folder = tmp_path / "application"
    folder.mkdir()
    for block in blocks("python"):
        name = block.split("\n", 1)[0].removeprefix("# ")
        (folder / name).write_text(block)
    return folder


def run(application: Path, *arguments: str) -> str:
    """Run an example to its end, and give all that it and its processes said."""
    done = subprocess.run(  # noqa: S603 -- this interpreter and the page's own examples.
        [sys.executable, *arguments],
        cwd=application,
        # Then each write reaches the shared output by itself, as in many containers.
        env={**os.environ, "PYTHONUNBUFFERED": "1"},
        stdout=subprocess.PIPE,
        stderr=subprocess.STDOUT,
        text=True,
        check=True,
        timeout=60,
    )
    return done.stdout


def test_the_examples_print_what_the_page_shows(
    application: Path, root: Path, receiver: Receiver
) -> None:
    """The processes on one root push one file, and the log has the fields of each record."""
    processes, records = blocks("text")
    assert run(application, "parent.py", str(root), receiver.endpoint) == processes
    assert [push.status for push in receiver.pushes()] == [201]
    assert sorted(str(row["process"]) for row in receiver.producers()) == ["parent", "task", "task"]
    assert run(application, "logs.py") == records


def test_the_example_of_a_test_passes(application: Path) -> None:
    """It writes through a fake run, so it needs no receiver."""
    assert "1 passed" in run(application, "-m", "pytest", "test_handler.py")


def test_the_example_of_a_service_ends_on_sigterm(
    application: Path, root: Path, receiver: Receiver
) -> None:
    """Its handler leaves the block, which pushes the rows."""
    command = [sys.executable, "serve.py", str(root), receiver.endpoint]
    with subprocess.Popen(  # noqa: S603 -- this interpreter and the page's own example.
        command, cwd=application, stdout=subprocess.PIPE, text=True
    ) as service:
        assert service.stdout is not None
        run_id = service.stdout.readline().removeprefix("run ").strip()
        until(lambda: any(root.glob(f"{run_id}.*.duckdb")))
        service.send_signal(signal.SIGTERM)
        assert service.wait(30) == 0
    assert {row["_transect_run_id"] for row in receiver.rows("web", "requests")} == {run_id}
