# Copyright 2026 Steven Cutting
"""A threaded, loopback-only HTTP receiver used by the MVP done check."""

from __future__ import annotations

import hashlib
import json
import os
import re
import threading
from contextlib import suppress
from dataclasses import dataclass, field, replace
from http import HTTPStatus
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path
from tempfile import TemporaryDirectory
from typing import TYPE_CHECKING, Literal, Self, cast

import duckdb
from receiver_layout import FileKey, ReceivedFile, ReceivedRow, Slot, inspect_file

if TYPE_CHECKING:
    from collections.abc import Callable
    from io import BufferedIOBase
    from types import TracebackType

Action = Literal["ok", "slow", "lose", "refuse"] | int
_MEDIA_TYPE = "application/vnd.transect.duckdb; version=1"
_ROUTE = re.compile(
    r"/v1/runs/([0-9a-f]{8}(?:-[0-9a-f]{4}){3}-[0-9a-f]{12})/files/0*([1-9][0-9]{0,18})"
)
_BUFFER = 1 << 18


@dataclass(eq=False, slots=True)
class Fault:
    """A slow push sets entered after receipt and awaits release before its answer."""

    action: Action
    once: bool
    entered: threading.Event = field(default_factory=threading.Event)
    release: threading.Event = field(default_factory=threading.Event)


@dataclass(frozen=True, slots=True)
class Push:
    """One fully received HTTP attempt, including repeats, refusals and lost answers."""

    key: FileKey
    digest: str
    repeat: bool
    action: Action
    finished: threading.Event = field(default_factory=threading.Event)


def _save_body(source: BufferedIOBase, path: Path, length: int) -> str:
    digest = hashlib.sha256()
    with path.open("wb") as target:
        remaining = length
        while remaining:
            chunk = source.read(min(remaining, _BUFFER))
            if not chunk:
                msg = "incomplete request body"
                raise EOFError(msg)
            digest.update(chunk)
            target.write(chunk)
            remaining -= len(chunk)
        target.flush()
        os.fsync(target.fileno())
    return digest.hexdigest()


class _Handler(BaseHTTPRequestHandler):
    protocol_version = "HTTP/1.1"
    timeout = 30

    def log_message(self, _format: str, *_args: object) -> None:
        """The receiver keeps structured request history in memory."""

    def reply(self, status: int, **body: object) -> None:
        data = json.dumps(body).encode()
        self.send_response(status)
        self.send_header("Content-Type", "application/json")
        self.send_header("Connection", "close")
        self.send_header("Content-Length", str(len(data)))
        self.end_headers()
        self.wfile.write(data)

    def do_POST(self) -> None:
        self.close_connection = True
        route = _ROUTE.fullmatch(self.path)
        if not route:
            self.reply(HTTPStatus.NOT_FOUND)
            return
        length = self.headers.get("Content-Length", "")
        if not length.isascii() or not length.isdecimal():
            self.reply(HTTPStatus.LENGTH_REQUIRED)
            return
        key = (route[1], int(route[2]))
        owner = cast("_Server", self.server).receiver
        # The client may abandon its socket at its deadline while the receiver still holds it.
        with (
            suppress(ConnectionError, EOFError, TimeoutError),
            TemporaryDirectory(dir=owner.directory) as temp,
        ):
            path = Path(temp) / "upload.duckdb"
            digest = _save_body(self.rfile, path, int(length))
            owner.receive(self, key, path, digest)


class _Server(ThreadingHTTPServer):
    request_queue_size = 64

    def __init__(self, receiver: Receiver, port: int) -> None:
        self.receiver = receiver
        super().__init__(("127.0.0.1", port), _Handler)


class Receiver:
    """A controllable receiver whose published files can be inspected after client exit."""

    def __init__(self, directory: Path) -> None:
        """Keep received files beneath the test's temporary directory."""
        self.directory = directory
        directory.mkdir(parents=True, exist_ok=True)
        self._port = 0
        self._server: _Server | None = None
        self._listener: threading.Thread | None = None
        self._changed = threading.Condition()
        self._faults: dict[FileKey | None, Fault] = {}
        self._holding: dict[Push, Fault] = {}
        self._stopping = False
        self._comparisons = 0
        self._pushes: list[Push] = []
        self._files: dict[FileKey, ReceivedFile] = {}
        self._refused: dict[FileKey, ReceivedFile] = {}
        self._digests: dict[FileKey, str] = {}
        self._failures: list[str] = []

    def __enter__(self) -> Self:
        """Start the loopback listener."""
        self.up()
        return self

    def __exit__(
        self,
        _typ: type[BaseException] | None,
        _exc: BaseException | None,
        _traceback: TracebackType | None,
    ) -> None:
        """Close the listener and unblock any held answers."""
        self.down()
        with self._changed:
            self._stopping = True
            for fault in self._holding.values():
                fault.release.set()
            self._changed.wait_for(lambda: not self._holding and not self._comparisons)

    @property
    def endpoint(self) -> str:
        """The same endpoint is used when the receiver goes down and comes back."""
        return f"http://127.0.0.1:{self._port}"

    def up(self) -> None:
        """Listen on an ephemeral port initially and rebind that port on restart."""
        if self._server is None:
            self._server = _Server(self, self._port)
            self._port = self._server.server_port
            self._listener = threading.Thread(
                target=self._server.serve_forever, args=(0.02,), daemon=True
            )
            self._listener.start()

    def down(self) -> None:
        """Stop accepting TCP connections."""
        if self._server is not None and self._listener is not None:
            self._server.shutdown()
            self._server.server_close()
            self._listener.join()
            self._server = None

    @property
    def files(self) -> dict[FileKey, ReceivedFile]:
        """Snapshot of durably received files, indexed by their envelope."""
        with self._changed:
            return self._files.copy()

    @property
    def refused(self) -> dict[FileKey, ReceivedFile]:
        """Refused files retained separately to check precisely which rows were lost."""
        with self._changed:
            return self._refused.copy()

    @property
    def pushes(self) -> list[Push]:
        """Attempts in receipt order, including every ordinary error and repeat."""
        with self._changed:
            return self._pushes.copy()

    @property
    def failures(self) -> list[str]:
        """Protocol violations remain visible even when the sender retries."""
        with self._changed:
            self._changed.wait_for(lambda: not self._comparisons)
            return self._failures.copy()

    def wait_for(self, predicate: Callable[[], bool], timeout: float = 20) -> bool:
        """Wait for a receipt, answer or recorded failure to satisfy a predicate."""
        with self._changed:
            return self._changed.wait_for(predicate, timeout)

    def fault(self, action: Action, key: FileKey | None = None, *, once: bool = False) -> Fault:
        """Install a fault for every push or for one envelope. A named fault takes priority."""
        fault = Fault(action, once)
        with self._changed:
            self._faults[key] = fault
        return fault

    def clear_fault(self, key: FileKey | None = None) -> None:
        """Restore ordinary handling for the given envelope or for all unnamed pushes."""
        with self._changed:
            self._faults.pop(key, None)

    def latest(self) -> dict[Slot, ReceivedRow]:
        """Keep the highest position for each run, table, tenant path and key."""
        result: dict[Slot, ReceivedRow] = {}
        for received in self.files.values():
            for row in received.rows(keyed_only=True):
                definition = received.definitions[row.table]
                tenant = (
                    tuple(row.tenant[level] for level in definition["tenant_levels"])
                    if row.tenant is not None
                    else None
                )
                keys = tuple(row.values[col] for col in sorted(definition["key"]))
                slot = (row.run_id, row.table, tenant, keys)
                if slot not in result or result[slot].position < row.position:
                    result[slot] = row
        return result

    def _inspect(
        self, media: str | None, key: FileKey, path: Path
    ) -> tuple[ReceivedFile | None, HTTPStatus | None]:
        if media != _MEDIA_TYPE:
            return None, HTTPStatus.UNSUPPORTED_MEDIA_TYPE
        try:
            return inspect_file(path, key), None
        except (duckdb.Error, ValueError, KeyError, TypeError) as exc:
            with self._changed:
                self._failures.append(f"{key}: {exc}")
            return None, HTTPStatus.INTERNAL_SERVER_ERROR

    def receive(self, handler: _Handler, key: FileKey, path: Path, digest: str) -> None:
        """Validate producer references before an answer. Payload rows stay in DuckDB."""
        valid, error = self._inspect(handler.headers.get("Content-Type"), key, path)
        with self._changed:
            target = key if key in self._faults else None
            fault = self._faults.get(target, Fault("ok", once=False))
            if fault.once:
                del self._faults[target]
            action = error or fault.action
            original = self._files.get(key)
            repeat = original is not None
            push = Push(key, digest, repeat, action)
            if valid is not None:
                self._failures.extend(
                    f"{key}: duplicate keyed slot in {table}" for table in valid.duplicate_slots
                )
            if valid is not None and repeat and digest != self._digests[key]:
                self._failures.append(f"{key}: repeat SHA-256 differs from stored file")
            if valid is not None and not repeat and not isinstance(action, int):
                self._store(valid, key, digest, refused=action == "refuse")
            self._pushes.append(push)
            if action == "slow":
                self._holding[push] = fault
                if self._stopping:
                    fault.release.set()
            fault.entered.set()
            self._changed.notify_all()
        try:
            if action == "slow":
                fault.release.wait()
            if original is not None and valid is not None:
                with self._changed:
                    self._comparisons += 1
                try:
                    self._answer(handler, action, key)
                finally:
                    self._compare_repeat(key, original, valid)
            else:
                self._answer(handler, action, key)
        finally:
            with self._changed:
                self._holding.pop(push, None)
                push.finished.set()
                self._changed.notify_all()

    def _compare_repeat(self, key: FileKey, first: ReceivedFile, repeat: ReceivedFile) -> None:
        try:
            if not first.same_rows(repeat):
                with self._changed:
                    self._failures.append(f"{key}: repeat rows differ from stored file")
        except (duckdb.Error, ValueError, TypeError, KeyError) as exc:
            with self._changed:
                self._failures.append(f"{key}: error comparing repeat rows: {exc}")
        finally:
            with self._changed:
                self._comparisons -= 1
                self._changed.notify_all()

    def _store(self, received: ReceivedFile, key: FileKey, digest: str, *, refused: bool) -> None:
        run, number = key
        prefix = "refused" if refused else "accepted"
        path = self.directory / f"{prefix}-{run}-{number}.duckdb"
        received.path.replace(path)
        # Persist the directory entry before a confirmation allows the sender to delete its copy.
        fd = os.open(self.directory, os.O_RDONLY)
        try:
            os.fsync(fd)
        finally:
            os.close(fd)
        if refused:
            self._refused[key] = replace(received, path=path)
        else:
            self._files[key] = replace(received, path=path)
            self._digests[key] = digest

    @staticmethod
    def _answer(handler: _Handler, action: Action, key: FileKey) -> None:
        run, number = key
        if action == "refuse":
            handler.reply(
                HTTPStatus.UNPROCESSABLE_ENTITY,
                refused=True,
                run_id=run,
                file=number,
                reason="test refusal",
            )
        elif isinstance(action, int):
            handler.reply(action)
        elif action != "lose":
            handler.reply(HTTPStatus.OK, confirmed=True, run_id=run, file=number)
