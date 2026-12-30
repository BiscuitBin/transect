# Copyright 2026 Steven Cutting
"""The first application's shape, for the done check: a parent and eight tasks on one root.

pytest starts the parent, which establishes first and so is the writer. The parent starts the
tasks. Each of the nine is an interpreter of its own that runs ``done_process.py``.
"""

from __future__ import annotations

import json
import os
import signal
import socket
import subprocess
import sys
from contextlib import suppress
from dataclasses import KW_ONLY, dataclass
from datetime import timedelta
from pathlib import Path
from typing import TYPE_CHECKING, Any, Self

from transectpy import Config

if TYPE_CHECKING:
    from collections.abc import Sequence
    from types import TracebackType

    from receiver import Receiver

TASKS = 8
CI, SIGN_OFF = 5_000, 100_000
"""The rows that each process writes, by default and with ``--sign-off``."""
_ANSWER_WITHIN = 300.0


@dataclass(frozen=True)
class Scale:
    """How large the done check is."""

    rows: int
    """What each process writes, or the least of it."""
    waiting: int
    """The same where every file must wait: more would pass the limit of the writer's files."""
    config: Config
    burst: Config
    """The same limits, with a queue that a burst fills."""
    patience: float
    """How many seconds a file may take to close by its age and arrive."""


def with_limits(config: Config, **changes: int | timedelta) -> Config:
    """Give the same limits but for these."""
    limits: dict[str, Any] = vars(config) | changes
    return Config(**limits)


@dataclass(frozen=True)
class Report:
    """What a process wrote and what its client said of it, last of all or up to its death."""

    run_id: str
    pid: int
    index: int
    tables: Sequence[str]
    written: int
    """How many rows; for a killed process, how many at most."""
    acknowledged: int
    """The highest position that it saw stored, with every one below, before any loss."""
    snapshot: dict[str, Any]
    warnings: list[dict[str, Any]]
    closing_took: float
    killed: bool

    def table(self, name: str) -> dict[str, Any]:
        """Give a table's counters."""
        table: dict[str, Any] = self.snapshot["tables"][name]
        return table

    def counted(self, name: str) -> int:
        """Give the rows of a table that this run counted as refused or lost."""
        kinds = ("rejected_", "lost_", "discarded_")
        return sum(count for kind, count in self.table(name).items() if kind.startswith(kinds))


class Process:
    """One of the interpreters, and the test's end of its standard input and output."""

    def __init__(self, end: socket.socket, settings: dict[str, Any]) -> None:
        """Tell a process that has started, or will, how to establish."""
        end.settimeout(_ANSWER_WITHIN)
        self._end = end
        self._answers = end.makefile("r", encoding="utf-8")
        self._settings = settings
        self._last: dict[str, Any] = {}
        self._send(settings)

    def established(self) -> None:
        """Wait until its run is in force."""
        ready = self._hear()
        self.run_id: str = ready["run_id"]
        self.pid: int = ready["pid"]

    def write(self, count: int, *, paced: bool = True) -> None:
        """Have it write rows. If it is paced, every one is stored or lost before ``wrote``."""
        self._send({"do": "write", "count": count, "paced": paced})

    def wrote(self) -> None:
        """Wait until it has."""
        assert self._hear() == {}

    def write_on(self, *, paced: bool = True) -> None:
        """Have it write until it hears the next command."""
        self._send({"do": "write_on", "paced": paced})

    def progress(self) -> Report:
        """Give its next report while it writes on."""
        self._last = self._hear()
        return self._report()

    def report(self) -> Report:
        """Have it stop, if it writes on, and report."""
        self._send({"do": "report"})
        return self._final()

    def end(self, count: int = 0) -> None:
        """Have it write some last rows as fast as it can, and leave its block at once."""
        self._send({"do": "end", "count": count, "paced": False})

    def ended(self) -> Report:
        """Wait until it has left its block."""
        return self._final()

    def kill(self) -> Report:
        """Kill it while it writes on, and give the last that it said."""
        os.kill(self.pid, signal.SIGKILL)
        for line in self._answers:
            # The last line may have been cut short.
            if line.endswith("\n"):
                self._last = json.loads(line)
        self.close()
        return self._report(killed=True)

    def close(self) -> None:
        """Close the test's end, at which a process that waits for a command leaves its block."""
        self._answers.close()
        self._end.close()

    def _final(self) -> Report:
        self._last = self._hear()
        while self._last["writing"]:
            self._last = self._hear()
        return self._report()

    def _report(self, *, killed: bool = False) -> Report:
        said = {name: value for name, value in self._last.items() if name != "writing"}
        index, tables = self._settings["index"], self._settings["tables"]
        return Report(self.run_id, self.pid, index, tables, killed=killed, **said)

    def _send(self, command: dict[str, Any]) -> None:
        self._end.sendall(json.dumps(command).encode() + b"\n")

    def _hear(self) -> dict[str, Any]:
        line = self._answers.readline()
        assert line, "the process has ended"
        answer: dict[str, Any] = json.loads(line)
        return answer


@dataclass
class Application:
    """The parent and its tasks, for the length of a block."""

    root: Path
    receiver: Receiver
    config: Config
    tables: Sequence[str]
    _: KW_ONLY
    tasks_to_start: int = TASKS
    final_push: bool = True
    """Whether the parent makes one. Every task does, should it be the writer when it ends."""

    def __enter__(self) -> Self:
        """Start the parent, and the tasks once it is the writer."""
        settings: dict[str, Any] = {
            "root": str(self.root),
            "endpoint": self.receiver.endpoint,
            "config": {
                name: value.total_seconds() if isinstance(value, timedelta) else value
                for name, value in vars(self.config).items()
            },
            "tables": self.tables,
        }
        pairs = [socket.socketpair() for _ in range(self.tasks_to_start + 1)]
        own, given = pairs.pop()
        theirs = [end.fileno() for _, end in pairs]
        program = Path(__file__).with_name("done_process.py")
        self._process = subprocess.Popen(  # noqa: S603 -- this interpreter and a program beside it.
            [sys.executable, str(program), *map(str, theirs)],
            stdin=given.fileno(),
            stdout=given.fileno(),
            pass_fds=theirs,
            start_new_session=True,
        )
        for end in (given, *(end for _, end in pairs)):
            end.close()
        self.tasks: list[Process] = []
        whose: dict[str, Any] = {"parent_run_id": None, "unnamed": False, "index": len(pairs)}
        self.parent = Process(own, settings | whose | {"final_push": self.final_push})
        try:
            self.parent.established()
            for index, (end, _) in enumerate(pairs):
                whose = {
                    "parent_run_id": self.parent.run_id,
                    "unnamed": index == 0,
                    "index": index,
                }
                self.tasks.append(Process(end, settings | whose | {"final_push": True}))
            for task in self.tasks:
                task.established()
        except BaseException:
            self._stop()
            raise
        return self

    def __exit__(
        self,
        error: type[BaseException] | None,
        _value: BaseException | None,
        _traceback: TracebackType | None,
    ) -> None:
        """Wait until every process has ended well, or after a failure kill what is left."""
        try:
            if error is None:
                code = self._process.wait(30)
                assert code in {0, -signal.SIGKILL}, "a process ended with an error"
        finally:
            self._stop()

    def _stop(self) -> None:
        with suppress(ProcessLookupError):
            os.killpg(self._process.pid, signal.SIGKILL)
        self._process.wait()
        for process in self.processes:
            process.close()

    @property
    def processes(self) -> Sequence[Process]:
        """Every process, the parent last."""
        return [*self.tasks, self.parent]

    def write(self, count: int, *, paced: bool = True) -> None:
        """Have every process write so many rows, all of them at once."""
        for process in self.processes:
            process.write(count, paced=paced)
        for process in self.processes:
            process.wrote()

    def reports(self) -> list[Report]:
        """Ask every process, the parent last."""
        return [process.report() for process in self.processes]

    def end(self, count: int = 0) -> list[Report]:
        """End every task at once, and then the parent, each with some last rows."""
        for task in self.tasks:
            task.end(count)
        reports = [task.ended() for task in self.tasks]
        self.parent.end(count)
        return [*reports, self.parent.ended()]
