# Copyright 2026 Steven Cutting
"""A child receives fresh logging state and the core's fork restrictions."""

from __future__ import annotations

import logging
import multiprocessing
import os
import threading
from contextlib import ExitStack
from typing import TYPE_CHECKING, TypedDict

import pytest
from transectpy import Config, Confluence, Fake, Producer, Production

if TYPE_CHECKING:
    from multiprocessing.process import BaseProcess
    from pathlib import Path


class Row(TypedDict):
    """A payload whose oversize write triggers a log record."""

    text: str


class BlockParent(logging.Handler):
    """Keep a host handler in flight across the fork."""

    def __init__(self) -> None:
        """The child can emit records immediately using its fresh delivery state."""
        super().__init__()
        self.parent = os.getpid()
        self.entered = threading.Event()
        self.resume = threading.Event()

    def emit(self, _record: logging.LogRecord) -> None:
        """Hold only the parent delivery thread."""
        if os.getpid() == self.parent:
            self.entered.set()
            self.resume.wait(timeout=8)


def _check_child(inherited: Confluence, fake: Fake, stack: ExitStack, root: Path) -> None:
    assert fake.records == []
    assert inherited.diagnostics()["run"] is None
    stack.close()
    with pytest.raises(RuntimeError, match="fork"), inherited.establish(Fake()):
        pass
    fresh = Confluence(Config(max_row_size=1))
    settings = Production(root, "http://localhost", Producer("fork-test"))
    with pytest.raises(RuntimeError, match="fork"), fresh.establish(settings):
        pass
    table = fresh.time_series(Row, namespace="logs", name="child", tenant=None)
    fake_child = Fake()
    with fresh.establish(fake_child), fresh.get_client() as client:
        client.write(table, Row(text="too long"))
    assert [record["outcome"] for record in fake_child.records] == ["rejected_oversize"]


def test_inherited_confluences_stay_inert(tmp_path: Path) -> None:
    """Production is refused even on a fresh confluence in the forked child."""
    conf = Confluence(Config(max_row_size=1))
    table = conf.time_series(Row, namespace="logs", name="parent", tenant=None)
    context = multiprocessing.get_context("fork")
    handler = BlockParent()
    logger = logging.getLogger("transectpy")
    fake = Fake()
    with ExitStack() as stack, conf.get_client() as client:
        stack.enter_context(conf.establish(fake))
        logger.addHandler(handler)
        try:
            client.write(table, Row(text="too long"))
            assert handler.entered.wait(timeout=3)
            _run_and_join(context.Process(target=_check_child, args=(conf, fake, stack, tmp_path)))
        finally:
            handler.resume.set()
            logger.removeHandler(handler)
        client.write(table, Row(text="x"))
    assert [r["outcome"] for r in fake.records] == ["rejected_oversize", "accepted"]


def _run_and_join(process: BaseProcess) -> None:
    process.start()
    try:
        process.join(timeout=5)
        assert process.exitcode == 0
    finally:
        if process.is_alive():
            process.kill()
            process.join(timeout=5)
        process.close()


def _first_confluence_in_child(root: Path) -> None:
    fresh = Confluence()
    with fresh.establish(Production(root, "http://localhost", Producer("child"))) as run:
        assert run.id


def _fork_before_first_confluence(root: Path) -> None:
    context = multiprocessing.get_context("fork")
    _run_and_join(context.Process(target=_first_confluence_in_child, args=(root,)))


def test_fork_before_first_confluence_can_establish_production(tmp_path: Path) -> None:
    """Importing the package alone does not make the child inherit a confluence."""
    fresh = multiprocessing.get_context("spawn")
    _run_and_join(fresh.Process(target=_fork_before_first_confluence, args=(tmp_path,)))
