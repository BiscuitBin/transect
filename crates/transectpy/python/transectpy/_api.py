# Copyright 2026 Steven Cutting
"""The confluence, its tables and handles, and the block that is a run."""

from __future__ import annotations

import atexit
import os
import time
from copy import deepcopy
from functools import cache
from typing import TYPE_CHECKING, Generic, TypeVar, cast, final

from . import _bridge, _results, _schema
from ._bridge import ClientClosedError, DeclarationError, EstablishError
from ._logging import (
    LOGGER_NAME,
    BrokenConnectionLog,
    Delivery,
    FailedDeleteLog,
    FailedPushLog,
    FailureKind,
    LogPhase,
    RefusedFileLog,
    SweptFileLog,
    TableFailureLog,
    UnreadableFileLog,
    deliver,
)
from ._results import (
    Attribution,
    Diagnostics,
    FakeRun,
    PushStatus,
    RecordedWrite,
    Run,
    RunDiagnostics,
    TableDiagnostics,
    WriteOutcome,
    WriterStatus,
    make,
)
from ._schema import Json
from ._settings import DETECT, Component, Config, Fake, Producer, Production

if TYPE_CHECKING:
    from types import TracebackType

__all__ = [
    "DETECT",
    "LOGGER_NAME",
    "Attribution",
    "BrokenConnectionLog",
    "Client",
    "ClientClosedError",
    "Component",
    "Config",
    "Confluence",
    "DeclarationError",
    "Diagnostics",
    "EstablishError",
    "FailedDeleteLog",
    "FailedPushLog",
    "FailureKind",
    "Fake",
    "FakeRun",
    "Json",
    "KeyedTable",
    "LogPhase",
    "Producer",
    "Production",
    "PushStatus",
    "RecordedWrite",
    "RefusedFileLog",
    "Run",
    "RunDiagnostics",
    "Scope",
    "SweptFileLog",
    "Table",
    "TableDiagnostics",
    "TableFailureLog",
    "UnreadableFileLog",
    "WriteOutcome",
    "WriterStatus",
]

_T = TypeVar("_T")
_RowT = TypeVar("_RowT")
_KeyT = TypeVar("_KeyT")
_ValueT = TypeVar("_ValueT")
_TenantT = TypeVar("_TenantT")
_TableTenantT = TypeVar("_TableTenantT")
_HandleT_co = TypeVar("_HandleT_co", covariant=True)


class _State:
    """What a confluence shares with its handles and its runs."""

    def __init__(self, config: Config) -> None:
        self.core = _bridge.Confluence(config)
        self.log = self.core.host_log()
        self.shutdown_timeout = config.shutdown_timeout.total_seconds()
        # What was written during the latest fake run, by its id and the write's index.
        self.values: dict[str, dict[int, dict[str, object]]] = {}

    def keep_values_of(self, run_id: str) -> dict[int, dict[str, object]]:
        """Give the values of a new fake run, which a write may have reached by now."""
        kept = self.values.setdefault(run_id, {})
        for old in self.values.keys() - {run_id}:
            self.values.pop(old, None)
        return kept


@final
class Scope(Generic[_TenantT]):
    """A declared tenant shape. It exists for the type checker, and holds nothing."""


@final
class Table(Generic[_RowT, _TableTenantT]):
    """A declared time series table: every accepted write adds a row."""

    namespace: str
    name: str
    component: Component | None


@final
class KeyedTable(Generic[_KeyT, _ValueT, _TableTenantT]):
    """A declared keyed state table: a write replaces the value held for its key."""

    namespace: str
    name: str
    component: Component | None


@final
class Client(Generic[_HandleT_co]):
    """A handle for one unit of work."""

    _state: _State
    _handle: _bridge.Client

    def __enter__(self) -> Client[_HandleT_co]:
        """Return this handle."""
        return self

    def __exit__(
        self,
        exc_type: type[BaseException] | None,
        exc: BaseException | None,
        traceback: TracebackType | None,
        /,
    ) -> None:
        """Close this handle."""
        self._handle.close()

    def write(self, /, *args: object, **kwargs: object) -> None:
        """Offer one row. Never blocks, and raises only once the block has ended."""
        self._write(args, **kwargs)

    def _write(self, args: tuple[object, ...], *, tenant: object = None) -> None:
        table, parts = (args[0], args[1:]) if args else (None, ())
        outcome, place = self._handle.write(_handle_of(table), parts, tenant)
        if place is not None:
            run_id, index = place
            self._state.values.setdefault(run_id, {})[index] = _supplied(parts)
            # A production run has a thread for this: a host's handler can block.
            deliver(self._state.log.take())
        if outcome == "discarded_client_closed":
            msg = "the block of this handle has ended"
            raise ClientClosedError(msg)


def _handle_of(table: object) -> _bridge.Table | None:
    # Not ``isinstance``, which can run code of the host's own.
    is_table = type(table) is Table or type(table) is KeyedTable
    return vars(table).get("_handle") if is_table else None


def _supplied(parts: tuple[object, ...]) -> dict[str, object]:
    """Copy the values of a write, so that the host can go on using its own."""
    supplied: dict[str, object] = {}
    try:
        for part in parts:
            if isinstance(part, dict):
                supplied.update(cast("dict[str, object]", part))
        return deepcopy(supplied)
    except Exception:  # noqa: BLE001 -- a refused write can hold anything, and a write never raises.
        return supplied


class _Establish:
    """The block that is a run."""

    def __init__(self, state: _State, reporter: Production | Fake) -> None:
        self._state = state
        self._reporter = reporter
        self._run: _bridge.Run
        self._delivery: Delivery | None

    def __enter__(self) -> Run:
        # The block may be in force already. So it is only changed once nothing can fail.
        state = self._state
        if isinstance(self._reporter, Fake):
            run = state.core.establish_fake()
            self._run, self._delivery = run, None
            values = state.keep_values_of(run.id)
            return make(FakeRun, {"id": run.id, "_handle": run, "_values": values})
        run = _establish_production(state.core, self._reporter)
        try:
            delivery = Delivery(state.log)
        except RuntimeError as error:
            run.end()
            raise EstablishError(str(error)) from error
        self._run, self._delivery = run, delivery
        # A host that never leaves the block still has its rows stored.
        atexit.register(self._end)
        return make(Run, {"id": run.id})

    def __exit__(
        self,
        exc_type: type[BaseException] | None,
        exc: BaseException | None,
        traceback: TracebackType | None,
        /,
    ) -> None:
        atexit.unregister(self._end)
        self._end()

    def _end(self) -> None:
        deadline = time.monotonic() + self._state.shutdown_timeout
        try:
            self._run.end()
        finally:
            if self._delivery is None:
                deliver(self._state.log.take())
            else:
                self._delivery.end(max(deadline - time.monotonic(), 0))


def _establish_production(core: _bridge.Confluence, reporter: Production) -> _bridge.Run:
    try:
        place, producer, final_push = reporter._settings  # noqa: SLF001 # pyright: ignore[reportPrivateUsage] -- the one place that reads them.
        host = (True, None) if producer.host is DETECT else (False, producer.host)
        identity = (
            producer.service,
            host,
            producer.process,
            producer.include_pid,
            producer.parent_run_id,
        )
        return core.establish_production(place, identity, final_push)
    except (AttributeError, TypeError, ValueError) as error:
        raise EstablishError(str(error)) from error


@cache
def _handle_process() -> None:
    """Tell the client about each fork from now on and about the exit, once in a process."""
    os.register_at_fork(after_in_child=_bridge.after_fork_in_child)
    # Before any run registers its own end, and so called after them all.
    atexit.register(_bridge.before_exit)


@final
class Confluence:
    """The object tables are declared against."""

    def __init__(self, config: Config | None = None, /) -> None:
        """Make a confluence with these limits, or with the defaults."""
        self._state = _State(Config() if config is None else config)
        self._tables: dict[tuple[str, str], object] = {}
        _handle_process()

    def _declare(
        self,
        cls: type[_T],
        schemas: tuple[object, ...],
        names: tuple[str, str],
        tenant: object,
        component: Component | None,
    ) -> _T:
        try:
            *key, values = [_schema.columns(schema) for schema in schemas]
            handle = self._state.core.declare(
                (
                    names,
                    key[0] if key else None,
                    values,
                    None if tenant is None else _schema.tenant_levels(tenant),
                    None if component is None else (component.name, component.version),
                )
            )
        except DeclarationError:
            raise
        except Exception as error:
            # An annotation can name anything, so reading one can raise anything.
            raise DeclarationError(str(error)) from error
        namespace, name = names
        table = make(
            cls, {"namespace": namespace, "name": name, "component": component, "_handle": handle}
        )
        # The core has refused a declaration that differs from the first of its name.
        return cast("_T", self._tables.setdefault(names, table))

    def time_series(
        self,
        row: type[_RowT],
        /,
        *,
        namespace: str,
        name: str,
        tenant: type[_TenantT] | None,
        component: Component | None = None,
    ) -> Table[_RowT, _TenantT | None]:
        """Declare a time series table whose columns are the fields of ``row``."""
        table = cast("type[Table[_RowT, _TenantT | None]]", Table)
        return self._declare(table, (row,), (namespace, name), tenant, component)

    def keyed_state(  # noqa: PLR0913 -- the approved signature.
        self,
        key: type[_KeyT],
        values: type[_ValueT],
        /,
        *,
        namespace: str,
        name: str,
        tenant: type[_TenantT] | None,
        component: Component | None = None,
    ) -> KeyedTable[_KeyT, _ValueT, _TenantT | None]:
        """Declare a keyed state table: one value for each key, within each tenant."""
        table = cast("type[KeyedTable[_KeyT, _ValueT, _TenantT | None]]", KeyedTable)
        return self._declare(table, (key, values), (namespace, name), tenant, component)

    def establish(self, reporter: Production | Fake, /) -> _Establish:
        """Give this confluence a reporter for the length of a block."""
        return _Establish(self._state, reporter)

    def scope(self, tenant: type[_TenantT], /) -> Scope[_TenantT]:  # noqa: ARG002 -- it is for the type checker.
        """Declare the shape of a tenant that handles are opened with."""
        return Scope()

    def get_client(self, /, *args: object, **kwargs: object) -> Client[object]:
        """Open a handle for one unit of work. Never fails and never blocks."""
        return self._get_client(*args, **kwargs)

    def _get_client(self, _scope: object = None, tenant: object = None, /) -> Client[object]:
        handle = self._state.core.get_client(tenant)
        fields = {"_state": self._state, "_handle": handle}
        return make(cast("type[Client[object]]", Client), fields)

    def diagnostics(self) -> Diagnostics:
        """Give a snapshot of the counters and of the latest run. Never fails."""
        return _results.diagnostics(self._state.core.diagnostics())
