# Copyright 2026 Steven Cutting
"""The tests' receiver: a small HTTP server that keeps what the client pushes to it."""

from __future__ import annotations

import hashlib
import json
import re
import threading
from dataclasses import dataclass
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from typing import TYPE_CHECKING, Any, cast

import duckdb_files
from receiver_layout import LayoutError, check

if TYPE_CHECKING:
    from collections.abc import Mapping, Sequence
    from datetime import timedelta
    from pathlib import Path

_PATH = re.compile(r"/v1/runs/([0-9a-f]{8}(?:-[0-9a-f]{4}){3}-[0-9a-f]{12})/files/([1-9][0-9]*)")
_CONTENT_TYPE = "application/vnd.transect.duckdb; version=1"

STORED, REPEATED, REFUSED = 201, 200, 422
NO_SUCH_PATH, NO_LENGTH, UNKNOWN_FORMAT, BROKEN = 404, 411, 415, 500


@dataclass(frozen=True)
class Push:
    """One PUT the receiver took, a repeat included, and the status it gave or would give."""

    run_id: str
    file_number: int
    status: int
    sha256: str


class Receiver:
    """The receiver of decision 0013, on the loopback interface.

    It checks the layout of each new file before it stores it, keeps every hash, records every
    push and the most requests it held open at once, and can be told to misbehave.
    ``failures`` holds what no client that keeps the contract does, and the fixture fails a
    test that ends with one.
    """

    def __init__(self, directory: Path) -> None:
        """Listen on a free port, and keep the files in ``directory``."""
        self.failures: list[str] = []
        self._directory = directory
        self._lock = threading.Lock()
        self._pushes: list[Push] = []
        self._stored: dict[tuple[str, int], tuple[str, Path]] = {}
        self._faults: list[int | str | None] = []
        self._delay = threading.Event()
        self._delay_for = 0.0
        self._open = 0
        self._most_open = 0
        self._server: _Server | None = None
        self._port = 0
        self.come_back()

    @property
    def endpoint(self) -> str:
        """The address, which stays the same while the receiver is down."""
        return f"http://127.0.0.1:{self._port}"

    def pushes(self) -> Sequence[Push]:
        """Give every push so far, in the order they came."""
        with self._lock:
            return list(self._pushes)

    def most_at_once(self) -> int:
        """Give the most requests it was handling at one moment, slow ones included."""
        return self._most_open

    def files(self) -> Sequence[Path]:
        """Give the files it stored, in the order they came."""
        with self._lock:
            return [file for _, file in self._stored.values()]

    def rows(self, namespace: str, name: str) -> Sequence[Mapping[str, object]]:
        """Give a table's rows across every file."""
        return [row for file in self.files() for row in duckdb_files.rows(file, namespace, name)]

    def producers(self) -> Sequence[Mapping[str, object]]:
        """Give the producer rows across every file."""
        return self.rows("transect", "producers")

    def definitions(self) -> Mapping[tuple[str, str], Mapping[str, object]]:
        """Give the definition of each table that a file names."""
        return {
            (str(row["namespace"]), str(row["name"])): json.loads(str(row["definition"]))
            for row in self.rows("transect", "tables")
        }

    def go_down(self) -> None:
        """Stop listening."""
        if self._server is not None:
            self._server.shutdown()
            self._server.server_close()
            self._server = None

    def come_back(self) -> None:
        """Listen again on the same port."""
        self._server = _Server(("127.0.0.1", self._port), _Handler)
        self._server.receiver = self
        self._port = self._server.server_port
        threading.Thread(target=self._server.serve_forever, args=(0.02,), daemon=True).start()

    def close(self) -> None:
        """Go down for good, and let go of every answer held back."""
        self._delay.set()
        self.go_down()

    def be_slow(self, delay: timedelta) -> None:
        """Hold each answer back for this long from now on."""
        self._delay_for = delay.total_seconds()

    def refuse_next(self, reason: str) -> None:
        """Refuse the next file for good."""
        self._faults.append(reason)

    def fail_next(self, status: int = 500) -> None:
        """Answer the next push with a status that is neither a confirmation nor a refusal."""
        self._faults.append(status)

    def lose_next_confirmation(self) -> None:
        """Store the next file, then close the connection with no answer."""
        self._faults.append(None)

    def take(self, handler: _Handler) -> None:
        """Read one push, decide its answer, and give it."""
        with self._lock:
            self._open += 1
            self._most_open = max(self._most_open, self._open)
        try:
            path = _PATH.fullmatch(handler.path)
            length = handler.headers["Content-Length"]
            if path is None or length is None:
                self.failures.append(f"not a push: {handler.path} {handler.headers}")
                handler.answer(NO_SUCH_PATH if path is None else NO_LENGTH, {})
                return
            body = handler.rfile.read(int(length))
            if len(body) < int(length):
                # The client gave up. A body that ends short is neither stored nor refused.
                return
            if handler.headers["Content-Type"] != _CONTENT_TYPE:
                self.failures.append(f"not a known format: {handler.headers}")
                handler.answer(UNKNOWN_FORMAT, {})
                return
            run_id, number = path[1], int(path[2])
            named = {"run_id": run_id, "file": number}
            with self._lock:
                digest = hashlib.sha256(body).hexdigest()
                status, answer = self._decide((run_id, number), body, digest)
                self._pushes.append(Push(run_id, number, status, digest))
            self._delay.wait(self._delay_for)
            if answer is not None:
                handler.answer(status, named | answer)
        except ConnectionError:
            # The client gave up on a slow answer.
            pass
        finally:
            with self._lock:
                self._open -= 1

    def _decide(
        self, key: tuple[str, int], body: bytes, digest: str
    ) -> tuple[int, dict[str, object] | None]:
        fault = self._faults.pop(0) if self._faults else 0
        if isinstance(fault, str):
            return REFUSED, {"refused": True, "reason": fault}
        if fault:
            return fault, {}
        answer: dict[str, object] | None = None if fault is None else {"confirmed": True}
        if key not in self._stored:
            file = self._directory / f"{key[0]}.{key[1]}.received"
            file.write_bytes(body)
            try:
                check(file, *key)
            except LayoutError as error:
                file.unlink()
                self.failures.append(f"{key}: {error}")
                return BROKEN, {}
            self._stored[key] = digest, file
            return STORED, answer
        if self._stored[key][0] != digest:
            self.failures.append(f"a repeat of {key} has other bytes")
            return REFUSED, {
                "refused": True,
                "reason": "the repeat's bytes differ from the stored file",
            }
        return REPEATED, answer


class _Server(ThreadingHTTPServer):
    daemon_threads = True
    receiver: Receiver


class _Handler(BaseHTTPRequestHandler):
    protocol_version = "HTTP/1.1"

    def do_PUT(self) -> None:
        self.close_connection = True
        cast("_Server", self.server).receiver.take(self)

    def answer(self, status: int, body: dict[str, object]) -> None:
        data = json.dumps(body).encode()
        self.send_response(status)
        self.send_header("Content-Type", "application/json")
        self.send_header("Content-Length", str(len(data)))
        self.end_headers()
        self.wfile.write(data)

    def log_message(self, format: str, *args: Any) -> None:  # noqa: A002, ANN401 -- the base class's signature.
        """Say nothing: a test reads ``pushes`` instead."""
