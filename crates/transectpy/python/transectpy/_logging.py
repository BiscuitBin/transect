# Copyright 2026 Steven Cutting
"""Deliver native log records on Python threads, within this interpreter."""

from __future__ import annotations

import atexit
import json
import logging
import os
import sys
import threading
import time

from ._bridge import _after_fork_in_child, _LogChannel

_logger = logging.getLogger("transectpy")


class _Delivery:
    def __init__(self) -> None:
        self.inbox: _LogChannel | None = None
        self.worker: threading.Thread | None = None
        self.lifecycle = threading.Condition()
        self.requested = 0
        self.drained = 0
        self.stopped = False

    def channel(self) -> _LogChannel:
        with self.lifecycle:
            if self.inbox is None:
                self.inbox = _LogChannel()
            if self.stopped or sys.is_finalizing():
                self.inbox.stop()
            elif self.worker is None:
                worker = threading.Thread(target=self.deliver, name="transectpy-log", daemon=True)
                worker.start()
                self.worker = worker
            return self.inbox

    def deliver(self) -> None:
        try:
            self._deliver()
        finally:
            # Wake callers draining the queue even if the host's exception hook exits.
            self.stop()

    def _deliver(self) -> None:
        inbox = self.inbox
        if inbox is None:
            return
        while not self.stopped and not sys.is_finalizing():
            inbox.wait()
            # Acknowledge only requests made before this pass begins. A request
            # racing the last take() wakes us for another pass.
            with self.lifecycle:
                requested = self.requested
            while not self.stopped and not sys.is_finalizing():
                record = inbox.take()
                if record is None:
                    break
                level, event, message, fields = record
                extra = {key: json.loads(value) for key, value in fields.items()}
                # Python reserves LogRecord.name for the logger's own name.
                if "name" in extra:
                    extra["table_name"] = extra.pop("name")
                extra["event"] = event
                try:
                    _logger.log(level, message, extra=extra)
                except BaseException as error:  # noqa: BLE001 -- host handlers cannot disable delivery.
                    sys.excepthook(type(error), error, error.__traceback__)
            with self.lifecycle:
                self.drained = requested
                self.lifecycle.notify_all()

    def drain(self, deadline: float) -> None:
        # An exit inside a host handler is already on the delivery thread.
        # Its records are next in the same FIFO once the handler returns.
        if self.stopped or threading.current_thread() is self.worker or sys.is_finalizing():
            return
        with self.lifecycle:
            if self.stopped or self.inbox is None or time.monotonic() >= deadline:
                return
            self.requested += 1
            requested = self.requested
            self.inbox.notify()
            remaining = min(threading.TIMEOUT_MAX, max(0.0, deadline - time.monotonic()))
            self.lifecycle.wait_for(lambda: self.drained >= requested or self.stopped, remaining)

    def stop(self) -> None:
        with self.lifecycle:
            self.stopped = True
            self.lifecycle.notify_all()
            if self.inbox is not None:
                self.inbox.stop()
            worker = self.worker
        # A host handler can be blocked indefinitely during interpreter exit.
        if (
            worker is not None
            and worker is not threading.current_thread()
            and not sys.is_finalizing()
        ):
            worker.join(timeout=0.25)


class _Process:
    def __init__(self) -> None:
        self.delivery = _Delivery()

    def forked(self) -> None:
        # Only the calling thread survived. Never acquire an inherited lock.
        if self.delivery.inbox is not None:
            _after_fork_in_child()
        self.delivery.stopped = True
        self.delivery = _Delivery()

    def stop(self) -> None:
        self.delivery.stop()


_process = _Process()
os.register_at_fork(after_in_child=_process.forked)
atexit.register(_process.stop)


def channel() -> _LogChannel:
    """Start delivery on first use and get the inbox used by native sinks."""
    return _process.delivery.channel()


def drain(deadline: float) -> None:
    """Wait for the daemon to deliver queued records within the shutdown budget."""
    _process.delivery.drain(deadline)
