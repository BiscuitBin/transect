# Copyright 2026 Steven Cutting
"""One process of the done check: the parent of the first application, or one of its tasks.

It is a program of its own. A command comes in on standard input and its answer goes out on
standard output, each a line of JSON. The parent's arguments are the descriptors that its
tasks get as theirs, so the test talks to a task directly, also once the parent is dead.
"""

from __future__ import annotations

import io
import json
import logging
import os
import select
import signal
import subprocess
import sys
import time
from datetime import timedelta
from typing import TYPE_CHECKING, Any

from done_workload import Workload
from transectpy import DETECT, LOGGER_NAME, Config, Producer, Production

if TYPE_CHECKING:
    from transectpy import Client

_RUN_FIELDS = (
    "role",
    "last_position",
    "stored_position",
    "confirmed_position",
    "push_failures",
    "unreadable_databases",
    "swept_rows_lost",
)
_DISCARDS = (
    "discarded_not_established",
    "discarded_closing",
    "discarded_client_closed",
    "discarded_foreign_table",
)


class _Warnings(logging.Handler):
    """The fields of every record that the client logs."""

    def __init__(self) -> None:
        super().__init__()
        self.fields: list[dict[str, Any]] = []

    def emit(self, record: logging.LogRecord) -> None:
        fields = vars(record).items()
        self.fields.append({name: value for name, value in fields if name.startswith("transect_")})


def _say(answer: dict[str, Any]) -> None:
    sys.stdout.write(json.dumps(answer) + "\n")
    sys.stdout.flush()


class _Process:
    def __init__(self) -> None:
        # Unbuffered, so that ``select`` sees each command that was not read yet.
        self.commands = io.FileIO(0, closefd=False)
        self.settings = settings = json.loads(self.commands.readline())
        self.warnings = _Warnings()
        logging.getLogger(LOGGER_NAME).addHandler(self.warnings)
        limits: dict[str, Any] = {
            name: timedelta(seconds=value)
            if isinstance(getattr(Config, name), timedelta)
            else value
            for name, value in settings["config"].items()
        }
        config = Config(**limits)
        self.work = Workload(config, settings["index"], settings["tables"])
        # Nine processes that each have so many rows on the way never fill the writer's queue.
        self.pace = config.queue_capacity // 10
        self.acknowledged = 0
        self.closing_took = 0.0

    def reporter(self) -> Production:
        """Name this process as ticket 43 says; one of them names another host and no pid."""
        parent, unnamed = self.settings["parent_run_id"], self.settings["unnamed"]
        producer = Producer(
            "billing-worker",
            host="another-host" if unnamed else DETECT,
            process="ingest_task" if parent else "parent",
            include_pid=not unnamed,
            parent_run_id=parent,
        )
        return Production(
            root=self.settings["root"],
            endpoint=self.settings["endpoint"],
            producer=producer,
            final_push=self.settings["final_push"],
        )

    def snapshot(self) -> dict[str, Any]:
        """Read what the client says of itself, and note what it has said was stored."""
        whole = self.work.confluence.diagnostics()
        run = whole.run
        assert run is not None
        tables = {name: dict(vars(table)) for (_, name), table in run.tables.items()}
        if not any(count for t in tables.values() for kind, count in t.items() if "lost_" in kind):
            self.acknowledged = run.stored_position
        return {
            **{name: getattr(run, name) for name in _RUN_FIELDS},
            "discarded": sum(getattr(whole, name) for name in _DISCARDS),
            "tables": tables,
        }

    def report(self, rows: int = 0) -> dict[str, Any]:
        """Say what was written, or will be once the next rows are."""
        snapshot = self.snapshot()
        return {
            "snapshot": snapshot,
            "written": self.work.written + rows,
            "writing": rows > 0,
            "acknowledged": self.acknowledged,
            "warnings": self.warnings.fields,
            "closing_took": self.closing_took,
        }

    def write_paced(self, client: Client[None], count: int) -> None:
        """Write rows a few at a time, each time once the ones before are stored or lost."""
        while count > 0:
            rows = min(count, self.pace)
            self.work.write(client, rows)
            count -= rows
            deadline = time.monotonic() + 60
            while (now := self.snapshot())["stored_position"] < now["last_position"]:
                assert time.monotonic() < deadline, now
                time.sleep(0.005)

    def write_on(self, client: Client[None], *, paced: bool) -> None:
        """Write until the next command, and report before each step: a kill leaves the last."""
        write = self.write_paced if paced else self.work.write
        while not select.select([self.commands], [], [], 0)[0]:
            _say(self.report(self.pace))
            write(client, self.pace)

    def serve(self, client: Client[None]) -> None:
        """Do what the test says until it ends this run."""
        for line in self.commands:
            command = json.loads(line)
            write = self.write_paced if command.get("paced") else self.work.write
            match command["do"]:
                case "write":
                    write(client, command["count"])
                    _say({})
                case "write_on":
                    self.write_on(client, paced=command["paced"])
                case "end":
                    write(client, command["count"])
                    return
                case _:
                    _say(self.report())


def _start(descriptor: int) -> subprocess.Popen[bytes]:
    task = subprocess.Popen([sys.executable, __file__], stdin=descriptor, stdout=descriptor)  # noqa: S603 -- this program.
    os.close(descriptor)
    return task


def _main() -> int:
    process = _Process()
    confluence = process.work.confluence
    with confluence.establish(process.reporter()) as run, confluence.get_client() as client:
        _say({"run_id": run.id, "pid": os.getpid()})
        tasks = [_start(int(descriptor)) for descriptor in sys.argv[1:]]
        process.serve(client)
        ending = time.monotonic()
    process.closing_took = time.monotonic() - ending
    _say(process.report())
    # The application goes on without its run until every task has ended.
    codes = {task.wait() for task in tasks}
    return 0 if codes <= {0, -signal.SIGKILL} else 1


if __name__ == "__main__":
    sys.exit(_main())
