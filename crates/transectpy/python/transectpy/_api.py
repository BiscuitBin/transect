# Copyright 2026 Steven Cutting
"""Python context managers and typed handles over the Rust facade."""

from __future__ import annotations

import time
from contextlib import contextmanager, suppress
from dataclasses import dataclass
from functools import partial
from typing import TYPE_CHECKING, Generic, Self, TypeVar, cast, overload

from . import _fake, _logging, _schema, _values
from ._bridge import _CoreConfluence
from ._schema import Json
from ._settings import Component, Config, Producer, Production
from ._types import Diagnostics, RecordedWrite

if TYPE_CHECKING:
    from collections.abc import Iterator, Mapping
    from types import TracebackType

    from ._bridge import _CoreClient, _CoreTable


__all__ = [
    "Client",
    "ClientClosedError",
    "Component",
    "Config",
    "Confluence",
    "DeclarationError",
    "Diagnostics",
    "Fake",
    "Json",
    "KeyedTable",
    "Producer",
    "Production",
    "RecordedWrite",
    "Run",
    "Table",
]

_Row = TypeVar("_Row")
_Key = TypeVar("_Key")
_Values = TypeVar("_Values")
_ABSENT = object()


class DeclarationError(ValueError):
    """A table declaration is invalid or conflicts with an existing declaration."""


class ClientClosedError(RuntimeError):
    """A write was attempted after the client left its context."""


def _identity(namespace: str, name: str) -> tuple[str, str]:
    try:
        return str.__str__(namespace), str.__str__(name)
    except TypeError as exc:
        raise DeclarationError(str(exc)) from exc


@dataclass(frozen=True, slots=True)
class _Declaration:
    handle: _CoreTable
    keys: dict[str, str] | None
    values: dict[str, str]


@dataclass(frozen=True, slots=True)
class _Table:
    _decl: _Declaration


class Table(_Table, Generic[_Row]):
    """Time series table accepting rows of its declared TypedDict."""


class KeyedTable(_Table, Generic[_Key, _Values]):
    """State table accepting a key and a separate dictionary of values."""


class Client:
    """A write handle for the thread or task that opened it."""

    def __init__(self, handle: _CoreClient, capture: _fake.Capture) -> None:
        """Wrap the handle opened by Confluence.get_client()."""
        self._handle = handle
        self._capture = capture
        self._max_row_size = handle.max_row_size

    def __enter__(self) -> Self:
        """Return this handle for writes in the block."""
        return self

    def __exit__(
        self,
        exc_type: type[BaseException] | None,
        exc_value: BaseException | None,
        traceback: TracebackType | None,
    ) -> None:
        """Close the handle even if the host block raises."""
        self._handle.close()

    @overload
    def write(
        self, table: Table[_Row], row: _Row, /, *, tenant: Mapping[str, object] | None = None
    ) -> None: ...

    @overload
    def write(
        self,
        table: KeyedTable[_Key, _Values],
        key: _Key,
        values: _Values,
        /,
        *,
        tenant: Mapping[str, object] | None = None,
    ) -> None: ...

    def write(
        self,
        table: object,
        row: object,
        values: object = _ABSENT,
        /,
        *,
        tenant: Mapping[str, object] | None = None,
    ) -> None:
        """Offer one row. Inspect diagnostics or fake records for the write decision."""
        handle = None
        keys = None
        translated = None
        if issubclass(type(table), _Table):
            decl = cast("_Table", table)._decl  # noqa: SLF001 -- a declared handle carries its native schema.
            handle = decl.handle
            if decl.keys is not None:
                keys = _values.row(decl.keys, row, self._max_row_size)
                if keys is not None:
                    translated = _values.row(decl.values, values, self._max_row_size)
            elif values is _ABSENT:
                translated = _values.row(decl.values, row, self._max_row_size)
        bound = _values.tenant(tenant)
        if translated is None or None in translated.values():
            arguments = (None, row) if values is _ABSENT else (row, values)
            write = partial(self._handle.write, handle, keys, translated, bound)
            outcome = self._capture.write(write, arguments)
        else:
            outcome, _ = self._handle.write(handle, keys, translated, bound)
        if outcome == "discarded_client_closed":
            msg = "client handle is closed"
            raise ClientClosedError(msg)


@dataclass(frozen=True, slots=True)
class Run:
    """Identity of the run established for this block."""

    id: str


class Fake:
    """Record writes and their outcomes in memory for inspection by the host."""

    def __init__(self) -> None:
        """Create an empty reporter."""
        self._archive: _fake.Archive | None = None

    @property
    def records(self) -> list[RecordedWrite]:
        """Return an owned snapshot of the most recent run on this reporter."""
        return [] if self._archive is None else self._archive.snapshot()


class Confluence:
    """Shared declarations, run lifetime and diagnostics for one client installation."""

    def __init__(self, config: Config | None = None) -> None:
        """Create a confluence using the given limits or the client's defaults."""
        config = Config() if config is None else config
        self._core = _CoreConfluence(config, _logging.channel())
        self._shutdown_timeout = config.shutdown_timeout
        self._capture = _fake.Capture()
        self._tables: dict[tuple[str, str], _Table] = {}

    def _declare(
        self,
        identity: tuple[str, str],
        schemas: tuple[object] | tuple[object, object],
        tenant: type[object] | None,
        component: Component | None,
    ) -> _Declaration:
        try:
            keys = _schema.columns(schemas[0]) if len(schemas) > 1 else None
            values = _schema.columns(schemas[-1])
            columns = values if keys is None else [*keys, *values]
            meta = None if component is None else (component.name, component.version)
            handle = self._core.declare(
                identity,
                columns,
                None if keys is None else [key for key, _, _ in keys],
                (_schema.tenant_levels(tenant), meta),
            )
        except (TypeError, ValueError, AttributeError) as exc:
            raise DeclarationError(str(exc)) from exc
        return _Declaration(
            handle,
            {n: kind for n, kind, _ in keys} if keys is not None else None,
            {n: kind for n, kind, _ in values},
        )

    def time_series(
        self,
        row: type[_Row],
        /,
        *,
        namespace: str,
        name: str,
        tenant: type[object] | None,
        component: Component | None = None,
    ) -> Table[_Row]:
        """Declare an append-only table from a row TypedDict and a tenant scope."""
        identity = _identity(namespace, name)
        declared: Table[_Row] = Table(self._declare(identity, (row,), tenant, component))
        return cast("Table[_Row]", self._tables.setdefault(identity, declared))

    def keyed_state(  # noqa: PLR0913 -- the public declaration names its key and values separately.
        self,
        key: type[_Key],
        values: type[_Values],
        /,
        *,
        namespace: str,
        name: str,
        tenant: type[object] | None,
        component: Component | None = None,
    ) -> KeyedTable[_Key, _Values]:
        """Declare state replaced by resolved tenant and key."""
        identity = _identity(namespace, name)
        declared: KeyedTable[_Key, _Values] = KeyedTable(
            self._declare(identity, (key, values), tenant, component)
        )
        return cast("KeyedTable[_Key, _Values]", self._tables.setdefault(identity, declared))

    @contextmanager
    def establish(self, reporter: Production | Fake) -> Iterator[Run]:
        """Establish one run and drain outstanding work within its shutdown budget."""
        if isinstance(reporter, Fake):
            guard = self._core.establish(None)
            reporter._archive = self._capture.archive(guard)  # noqa: SLF001 -- records remain accessible after exit.
        elif isinstance(reporter, Production):
            guard = self._core.establish(reporter._arguments())  # noqa: SLF001 -- unpack native arguments here.
        else:
            msg = "reporter must be Production or Fake"
            raise TypeError(msg)

        def finish() -> None:
            deadline = None
            try:
                deadline = time.monotonic() + self._shutdown_timeout
            finally:
                # A second signal can interrupt the clock while the host is unwinding.
                try:
                    guard.end()
                finally:
                    if isinstance(reporter, Fake):
                        self._capture.finished(guard.id)
                    if deadline is not None:
                        _logging.drain(deadline)

        try:
            yield Run(guard.id)
        except BaseException:
            # Cleanup must preserve the host's exception, traceback and explicit cause.
            with suppress(BaseException):
                finish()
            raise
        else:
            finish()

    def get_client(self, tenant: Mapping[str, object] | None = None) -> Client:
        """Open a handle with an optional default tenant path for its writes."""
        return Client(self._core.get_client(_values.tenant(tenant)), self._capture)

    def diagnostics(self) -> Diagnostics:
        """Snapshot the lifetime discards and the most recent run's counts."""
        return self._core.diagnostics()
