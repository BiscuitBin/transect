# Copyright 2026 Steven Cutting
"""Parent and task entry point. Each interpreter owns its confluence and writes its report."""

from __future__ import annotations

import json
import logging
import os
import signal
import sys
import time
from contextlib import ExitStack
from pathlib import Path
from typing import TYPE_CHECKING, Any

from done_harness import Peer
from done_workload import Workload
from transectpy import Config, Producer, Production

if TYPE_CHECKING:
    from done_harness import Packet

_STANDARD_FIELDS = vars(logging.makeLogRecord({})).keys()


class _Warnings(logging.Handler):
    def __init__(self) -> None:
        super().__init__(logging.WARNING)
        self.records: list[dict[str, Any]] = []

    def emit(self, record: logging.LogRecord) -> None:
        """Retain all structured fields attached by the binding, plus the message."""
        fields = {k: v for k, v in vars(record).items() if k not in _STANDARD_FIELDS}
        self.records.append({**fields, "message": record.getMessage(), "level": record.levelname})


def _reply(packet: Packet) -> None:
    sys.stdout.write(json.dumps(packet) + "\n")
    sys.stdout.flush()


class _Process:
    def __init__(self, settings: Packet, stack: ExitStack) -> None:
        self.stack = stack
        self.parent_id = os.environ.get("TRANSECT_PARENT_RUN_ID")
        self.custom = bool(settings["custom_host"])
        self.directory = Path(settings["directory"])
        self.root = Path(settings["root"])
        self.tasks: dict[int, Peer] = {}
        self.work = Workload(Config(**settings["config"]))
        self.warnings = _Warnings()
        logger = logging.getLogger("transectpy")
        logger.addHandler(self.warnings)
        process = "parent" if self.parent_id is None else "ingest_task"
        if self.custom:
            producer = Producer(
                "billing-worker",
                host="task-supplied-host",
                process=process,
                pid=None,
                parent_run_id=self.parent_id,
            )
        else:
            producer = Producer("billing-worker", process=process, parent_run_id=self.parent_id)
        run = stack.enter_context(
            self.work.conf.establish(
                Production(
                    self.root,
                    settings["endpoint"],
                    producer,
                    sweep=settings["sweep"],
                    final_push=settings["final_push"],
                )
            )
        )
        self.run_id = run.id
        self.client = stack.enter_context(self.work.conf.get_client())

    def fan_out(self, cmd: Packet) -> None:
        peers = [self.tasks[i] for i in cmd["targets"] if i >= 0]
        for peer in peers:
            peer.send({**cmd, "targets": [-1]})
        if -1 in cmd["targets"]:
            self.work.write(self.client, cmd["count"], cmd["mode"], pace=cmd["pace"])
        for peer in peers:
            assert peer.receive() == {}

    def child(self, cmd: Packet) -> Packet:
        i = cmd["i"]
        peer = self.tasks[i]
        op = cmd["op"]
        reply = peer.request({**cmd, "i": -1})
        if op == "kill":
            assert reply["run_id"] == peer.run_id
            peer.process.kill()
            assert peer.process.wait(timeout=10) == -signal.SIGKILL
        elif op not in {"end", "write_end"}:
            return reply
        else:
            assert peer.process.wait(timeout=15) == 0
        self.tasks.pop(i).stop()
        return reply

    def own(self, cmd: Packet) -> Packet:
        match cmd["op"]:
            case "snapshot":
                return {"snapshot": self.work.snapshot()}
            case "wait_stored":
                return {"snapshot": self.work.wait_stored()}
            case "kill":
                # The parent kills us after reading this reply. There is no clean close.
                snapshot = self.work.wait_stored()
                assert all(not any(t["failures"].values()) for t in snapshot["tables"].values())
                assert list((self.root / self.run_id).glob("*.duckdb.wal"))
                report = self.work.report(
                    self.parent_id,
                    self.warnings.records,
                    0,
                    custom_host=self.custom,
                    timed_out=False,
                )
                return {"run_id": self.run_id, "report": report.save(self.directory, killed=True)}
            case "write_end":
                self.work.write(self.client, cmd["count"], cmd["mode"], pace=cmd["pace"])
            case "end":
                pass
            case _:
                raise AssertionError(cmd)
        assert not self.tasks, "end each task before ending its parent"
        timed_out = False
        started = time.monotonic()
        try:
            self.stack.close()
        except TimeoutError:
            timed_out = True
        elapsed = time.monotonic() - started
        report = self.work.report(
            self.parent_id,
            self.warnings.records,
            elapsed,
            custom_host=self.custom,
            timed_out=timed_out,
        )
        return {"report": report.save(self.directory)}

    def serve(self) -> None:
        _reply({"run_id": self.run_id, "pid": os.getpid()})
        for line in sys.stdin:
            cmd = json.loads(line)
            if cmd["op"] == "start":
                assert self.parent_id is None
                assert cmd["i"] >= 0
                assert cmd["i"] not in self.tasks
                peer = Peer(cmd["settings"], self.run_id)
                self.tasks[cmd["i"]] = peer
                _reply({"run_id": peer.run_id})
            elif cmd["op"] == "write":
                self.fan_out(cmd)
                _reply({})
            elif cmd["i"] >= 0:
                _reply(self.child(cmd))
            else:
                _reply(self.own(cmd))
                if cmd["op"] in {"end", "write_end"}:
                    return


def _main() -> None:
    settings = json.loads(sys.stdin.readline())
    with ExitStack() as stack:
        process = _Process(settings, stack)
        try:
            process.serve()
        finally:
            for peer in process.tasks.values():
                peer.stop()


if __name__ == "__main__":
    _main()
