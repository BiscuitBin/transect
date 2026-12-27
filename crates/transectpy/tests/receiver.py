# Copyright 2026 Steven Cutting
"""The tests' receiver: a small HTTP server that keeps what the client pushes to it."""

from __future__ import annotations

import hashlib
import json
import re
import threading
import uuid
from dataclasses import dataclass
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from typing import TYPE_CHECKING, Any, cast

import duckdb_files
from receiver_layout import LayoutError, check

if TYPE_CHECKING:
    from collections.abc import Mapping, Sequence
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
    size: int


class Held:
    """An answer held back: ``arrived`` is set once it could be given, and ``let_go`` gives it."""

    def __init__(self) -> None:
        """Hold it from the start."""
        self.arrived = threading.Event()
        self.let_go = threading.Event()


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
        self._faults: list[int | str | Held | None] = []
        self._always: int | None = None
        self._held: list[Held] = []
        self._refused: list[Path] = []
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

    def refused(self) -> Sequence[Path]:
        """Give the files that ``refuse_next`` refused, which it keeps apart."""
        with self._lock:
            return list(self._refused)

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
        for held in self._held:
            held.let_go.set()
        self.go_down()

    def refuse_next(self, reason: str) -> None:
        """Refuse the next file for good."""
        self._faults.append(reason)

    def fail_next(self, status: int = 500) -> None:
        """Answer the next push with a status that is neither a confirmation nor a refusal."""
        self._faults.append(status)

    def fail_always(self, status: int | None) -> None:
        """Answer every push with this status from now on, or with ``None`` stop doing so."""
        self._always = status

    def hold_next(self) -> Held:
        """Store the next file, and hold its answer back until the test lets it go."""
        held = Held()
        self._held.append(held)
        self._faults.append(held)
        return held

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
            key = path[1], int(path[2])
            digest = hashlib.sha256(body).hexdigest()
            fault = self._next_fault()
            status, answer = self._decide(key, body, digest, fault)
            with self._lock:
                self._pushes.append(Push(*key, status, digest, len(body)))
            if isinstance(fault, Held):
                fault.arrived.set()
                fault.let_go.wait()
            if fault is not None:
                handler.answer(status, {"run_id": key[0], "file": key[1]} | answer)
        except ConnectionError:
            # The client gave up on a slow answer.
            pass
        finally:
            with self._lock:
                self._open -= 1

    def _next_fault(self) -> int | str | Held | None:
        with self._lock:
            return self._faults.pop(0) if self._faults else self._always or 0

    def _decide(
        self, key: tuple[str, int], body: bytes, digest: str, fault: int | str | Held | None
    ) -> tuple[int, dict[str, object]]:
        if isinstance(fault, int) and fault:
            return fault, {}
        file = self._directory / f"{key[0]}.{key[1]}.{uuid.uuid4()}"
        file.write_bytes(body)
        if isinstance(fault, str):
            with self._lock:
                self._refused.append(file)
            return REFUSED, {"refused": True, "reason": fault}
        # Not under the lock: a big file takes a while, and a test reads ``pushes`` meanwhile.
        broken = None if key in self._stored else _what_is_broken(file, key)
        with self._lock:
            return self._store(key, file, digest, broken)

    def _store(
        self, key: tuple[str, int], file: Path, digest: str, broken: LayoutError | None
    ) -> tuple[int, dict[str, object]]:
        if key not in self._stored:
            if broken is not None:
                file.unlink()
                self.failures.append(f"{key}: {broken}")
                return BROKEN, {}
            self._stored[key] = digest, file
            return STORED, {"confirmed": True}
        file.unlink()
        if self._stored[key][0] != digest:
            self.failures.append(f"a repeat of {key} has other bytes")
            return REFUSED, {
                "refused": True,
                "reason": "the repeat's bytes differ from the stored file",
            }
        return REPEATED, {"confirmed": True}


def _what_is_broken(file: Path, key: tuple[str, int]) -> LayoutError | None:
    try:
        check(file, *key)
    except LayoutError as error:
        return error
    return None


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
