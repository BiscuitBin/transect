# Copyright 2026 Steven Cutting
"""Drive a real parent and its tasks through the pipes that synchronize each case."""

from __future__ import annotations

import json
import os
import select
import signal
import subprocess
import sys
from dataclasses import asdict
from pathlib import Path
from typing import TYPE_CHECKING, Any, Self, TypedDict, Unpack, cast

from done_workload import Mode, Report, Snapshot
from transectpy import Config

if TYPE_CHECKING:
    from types import TracebackType

__all__ = ["Family", "Peer", "Report", "Snapshot"]

Packet = dict[str, Any]


class _ParentOptions(TypedDict, total=False):
    config: Config | None
    sweep: bool
    final_push: bool | None


class Peer:
    """One pipe in each direction to a fresh Python interpreter."""

    def __init__(self, settings: Packet, parent_id: str | None) -> None:
        """Wait for the new process to establish before handing out its run id."""
        env = os.environ.copy()
        if parent_id is not None:
            env["TRANSECT_PARENT_RUN_ID"] = parent_id
        else:
            env.pop("TRANSECT_PARENT_RUN_ID", None)
        self.process = subprocess.Popen(  # noqa: S603 -- a fixed sibling script, no shell.
            [sys.executable, str(Path(__file__).with_name("done_process.py"))],
            env=env,
            stdin=subprocess.PIPE,
            stdout=subprocess.PIPE,
            text=True,
            start_new_session=parent_id is None,
        )
        try:
            self.send(settings)
            ready = self.receive()
            assert ready["pid"] == self.process.pid
            self.run_id = str(ready["run_id"])
        except BaseException:
            self.stop()
            raise

    def send(self, packet: Packet) -> None:
        """Send a short command without waiting for the child's result."""
        pipe = self.process.stdin
        assert pipe is not None
        pipe.write(json.dumps(packet) + "\n")
        pipe.flush()

    def receive(self) -> Packet:
        """Read a complete acknowledgement, reporting a crashed or stalled worker."""
        pipe = self.process.stdout
        assert pipe is not None
        ready, _, _ = select.select([pipe], [], [], 150)
        assert ready, f"process {self.process.pid} did not answer"
        line = pipe.readline()
        assert line, f"process {self.process.pid} closed its pipe, status={self.process.poll()}"
        return cast("Packet", json.loads(line))

    def request(self, packet: Packet) -> Packet:
        """Send one command and await its acknowledgement."""
        self.send(packet)
        return self.receive()

    def stop(self) -> None:
        """Reap the interpreter and close its pipes, including on a test failure."""
        if self.process.poll() is None:
            self.process.kill()
        self.process.wait(timeout=10)
        for pipe in (self.process.stdin, self.process.stdout):
            if pipe is not None:
                pipe.close()


class Family:
    """A sweeping parent started by pytest, with tasks started by that parent."""

    def __init__(
        self,
        directory: Path,
        root: Path,
        endpoint: str,
        **options: Unpack[_ParentOptions],
    ) -> None:
        """Keep subprocess evidence outside the spool shared by parents and tasks."""
        self.directory = directory
        self.root = root
        self.settings = {
            "directory": str(directory),
            "root": str(root),
            "endpoint": endpoint,
            "config": asdict(options.get("config") or Config(shutdown_timeout=20.0)),
            "sweep": options.get("sweep", True),
            "final_push": options.get("final_push"),
            "custom_host": False,
        }
        self.parent = ""
        self.finished = False
        self.peer: Peer

    def __enter__(self) -> Self:
        """Start the parent in its own process group for bounded failure cleanup."""
        self.directory.mkdir(exist_ok=True, parents=True)
        self.root.mkdir(exist_ok=True, parents=True)
        self.peer = Peer(self.settings, None)
        self.parent = self.peer.run_id
        return self

    def __exit__(
        self,
        exc_type: type[BaseException] | None,
        _exc: BaseException | None,
        _tb: TracebackType | None,
    ) -> None:
        """Join the parent, terminating descendants too if an assertion interrupted a case."""
        try:
            if exc_type is None and not self.finished:
                self.finish()
        finally:
            if self.peer.process.poll() is None:
                os.killpg(self.peer.process.pid, signal.SIGKILL)
            self.peer.stop()

    def start_task(
        self,
        i: int,
        *,
        config: Config | None = None,
        final_push: bool = False,
        custom_host: bool = False,
    ) -> str:
        """Establish a non-sweeping task; an omitted config inherits the parent's limits."""
        settings = {
            **self.settings,
            "sweep": False,
            "final_push": final_push,
            "custom_host": custom_host,
        }
        if config is not None:
            settings["config"] = asdict(config)
        reply = self.peer.request({"op": "start", "i": i, "settings": settings})
        return str(reply["run_id"])

    def write(
        self, targets: list[int], count: int, *, mode: Mode = "single", pace: bool = True
    ) -> None:
        """Start all targets before waiting for completions; -1 addresses the parent."""
        assert len(targets) == len(set(targets))
        self.peer.request(
            {"op": "write", "targets": targets, "count": count, "mode": mode, "pace": pace}
        )

    def snapshot(self, i: int) -> Snapshot:
        """Read public diagnostics while a selected process is still established."""
        return cast("Snapshot", self.peer.request({"op": "snapshot", "i": i})["snapshot"])

    def wait_stored(self, i: int) -> Snapshot:
        """Wait at a storage boundary without ending the run."""
        return cast("Snapshot", self.peer.request({"op": "wait_stored", "i": i})["snapshot"])

    def _report(self, packet: Packet) -> Report:
        path = Path(self.peer.request(packet)["report"])
        return Report(**json.loads(path.read_text(encoding="utf-8")))

    def write_and_end(
        self, i: int, count: int, *, mode: Mode = "burst", pace: bool = False
    ) -> Report:
        """End directly after the last write, without a parent/pytest round trip."""
        return self._report({"op": "write_end", "i": i, "count": count, "mode": mode, "pace": pace})

    def end(self, i: int) -> Report:
        """End one task, reap it and load its saved report."""
        assert i >= 0
        return self._report({"op": "end", "i": i})

    def kill_stored(self, i: int) -> Report:
        """SIGKILL a task after it sends proof of a fully committed, still-open file."""
        return self._report({"op": "kill", "i": i})

    def finish(self) -> Report:
        """End the parent, reap it, and read its post-establish report."""
        report = self._report({"op": "end", "i": -1})
        assert self.peer.process.wait(timeout=15) == 0
        self.finished = True
        return report
