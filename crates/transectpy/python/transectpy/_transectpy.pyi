# Copyright 2026 Steven Cutting
"""The public Python API of the Transect client.

This stub is its canonical description: the package re-exports these names and no others,
and ``stubtest`` compares them with the built module. Rule and guarantee names are those of
``docs/specs/transect-client.allium``. Decision 0013 adopts the API and decision 0014
changes it: one process writes the files of a root folder, and the others send it their
rows.

In one screen::

    confluence = Confluence()                              # at import time, one per process

    class RequestLog(TypedDict):
        path: str
        status: int

    class Org(TypedDict):
        org: str

    request_log = confluence.time_series(
        RequestLog, namespace="web", name="request_log", tenant=Org
    )
    org = confluence.scope(Org)                             # what a handle's tenant must hold

    with confluence.establish(Production(root=..., endpoint=..., producer=Producer(service="web"))):
        with confluence.get_client(org, {"org": "acme"}) as client:
            client.write(request_log, {"path": "/", "status": 200})
"""

from collections.abc import Mapping, Sequence
from contextlib import AbstractContextManager
from datetime import datetime, timedelta
from enum import Enum
from os import PathLike
from types import TracebackType
from typing import (
    Final,
    Generic,
    Literal,
    Never,
    ParamSpec,
    Protocol,
    TypeAlias,
    TypedDict,
    TypeVar,
    final,
    overload,
)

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
    "__version__",
]

__version__: Final[str]

# --------------------------------------------------------------------------------------
# Column types
# --------------------------------------------------------------------------------------

Json: TypeAlias = dict[str, Json] | list[Json] | str | int | float | bool | None
"""The annotation for a ``json`` column.

A table's columns come from a ``TypedDict``, and each field's annotation names its column
type (ticket 38, "Row shape"):

==============  ===========  =========================================================
Annotation      Column type  A value fits when it is
==============  ===========  =========================================================
``bool``        boolean      ``True`` or ``False``
``int``         integer      an ``int`` within 64 bits, signed, and not a ``bool``
``float``       float        a finite ``float``: not NaN, not infinity, not an ``int``
``str``         text         a ``str`` that is valid UTF-8
``bytes``       bytes        ``bytes``
``datetime``    timestamp    an aware ``datetime``, kept as its instant in UTC
``Json``        json         what the alias names, with ``None`` only inside another
==============  ===========  =========================================================

An instant is cut to the microsecond. A ``Json`` value is up to 128 levels deep. An
``int`` in it is within 64 bits, signed, and a ``float`` in it is finite.

``NotRequired[T]`` makes a column optional. ``T | None`` without it is refused when the
table is declared. Nothing is converted: a write with a value that does not fit is
dropped whole and counted as ``rejected_invalid`` (decision 0013, "Python").
"""

_RowT = TypeVar("_RowT", bound=Mapping[str, object])
_KeyT = TypeVar("_KeyT", bound=Mapping[str, object])
_ValueT = TypeVar("_ValueT", bound=Mapping[str, object])
_TenantT = TypeVar("_TenantT", bound=Mapping[str, object])
# A table's second parameter: its tenant's ``TypedDict``, or ``None`` for a tenant-free table.
_TableTenantT = TypeVar("_TableTenantT", bound=Mapping[str, object] | None)
# A handle's parameter: the tenant it was opened with, or ``None``.
_HandleT_co = TypeVar("_HandleT_co", bound=Mapping[str, object] | None, covariant=True)
_HandleT_contra = TypeVar("_HandleT_contra", contravariant=True)
_OpenedT = TypeVar("_OpenedT")
_OpenedT_co = TypeVar("_OpenedT_co", covariant=True)
_WriteP = ParamSpec("_WriteP")
_OpenP = ParamSpec("_OpenP")

# --------------------------------------------------------------------------------------
# Errors
# --------------------------------------------------------------------------------------

class DeclarationError(Exception):
    """A table declaration was refused, and nothing changed (``Declaring.LoudFailure``).

    Raised by ``Confluence.time_series`` and ``Confluence.keyed_state`` for an invalid or
    reserved name, a malformed component, a repeated column, an annotation that names no
    column type, ``T | None`` on a required field, an invalid key, invalid tenant levels,
    or a redeclaration that differs from the first. A refused declaration fails loudly
    whenever it is made, during a run too (open question 36, accepted for the MVP).
    """

class EstablishError(Exception):
    """An establish was refused and made no run (``Establishing.LoudFailure``).

    Raised when ``establish`` is entered: nested inside an open establish, a production
    reporter in a forked child or on a confluence a forked child inherited, a fake
    reporter on an inherited confluence, a root folder that cannot hold the local
    databases, or a malformed endpoint or producer setting. If the host catches it, the
    confluence is as it was.
    """

class ClientClosedError(RuntimeError):
    """A write was made through a handle whose block has ended.

    The write is counted in ``discarded_client_closed`` first, and recorded by a fake
    reporter in force. Raised with or without a run (tickets 38 and 41; rule
    ``DiscardWriteThroughClosedHandleInPython``). The name is final.
    """

# --------------------------------------------------------------------------------------
# Settings
# --------------------------------------------------------------------------------------

@final
class Config:
    """The limits of one confluence. Every one has a default, and all are keyword-only.

    Settings come only from this object, never from the environment (ticket 38, "Python
    API"). Give every run on one root folder the same limits: the run that writes the
    files follows its own (decision 0014).

    A value below its minimum raises ``ValueError`` here, and one of the wrong type raises
    ``TypeError``, a ``bool`` given for an ``int`` included, so no confluence is made with
    it (``CreateConfluence``). Two rules span settings: ``queue_byte_limit`` is
    at least twice ``max_row_size``, and ``retry_max_wait`` is not below
    ``retry_initial_wait``.
    """

    def __init__(
        self,
        *,
        queue_capacity: int = 10_000,
        queue_byte_limit: int = 67_108_864,
        max_row_size: int = 262_144,
        file_max_age: timedelta = ...,
        file_max_size: int = 26_214_400,
        push_timeout: timedelta = ...,
        retry_initial_wait: timedelta = ...,
        retry_max_wait: timedelta = ...,
        shutdown_timeout: timedelta = ...,
        run_disk_limit: int = 104_857_600,  # noqa: PYI054 -- stubtest compares it with the module.
        root_disk_limit: int = 1_048_576_000,  # noqa: PYI054 -- the same.
    ) -> None: ...

    queue_capacity: Final[int]
    """Queued rows across all tables of one run. Default 10,000."""
    queue_byte_limit: Final[int]
    """Queued bytes of values across all tables of one run. Default 64 MiB."""
    max_row_size: Final[int]
    """Bytes of values in one row; a row of exactly this size is accepted. Default 256 KiB."""
    file_max_age: Final[timedelta]
    """How long a database file stays open after its first stored row. Default 5 minutes."""
    file_max_size: Final[int]
    """Bytes on disk, file and log, at which a database file closes. Default 25 MiB."""
    push_timeout: Final[timedelta]
    """The limit for one whole push attempt. Default 30 seconds."""
    retry_initial_wait: Final[timedelta]
    """The first upper bound of the random wait after a failed push. Default 1 second."""
    retry_max_wait: Final[timedelta]
    """The longest upper bound of that wait. Default 60 seconds."""
    shutdown_timeout: Final[timedelta]
    """The limit for the end of establish. Default 2 seconds."""
    run_disk_limit: Final[int]
    """Bytes on disk for the files of the run that writes them. Default 100 MiB."""
    root_disk_limit: Final[int]
    """Bytes on disk across a root folder. Default 1,000 MiB."""

@final
class Component:
    """The library or component that declares a table (ticket 43, "Name and version").

    ``name`` and ``version`` are text of 1 to 255 UTF-8 bytes with no control character,
    kept exactly as given. A malformed one makes the declaration fail loudly.
    """

    def __init__(self, name: str, *, version: str | None = None) -> None: ...

    name: Final[str]
    version: Final[str | None]

class _Detect(Enum):
    DETECT = "detect"

DETECT: Final = _Detect.DETECT
"""The default for ``Producer(host=...)``: read the operating system's host name."""

@final
class Producer:
    """Who produced a production run's rows, fixed when the run is established (ticket 43).

    ``service``
        The application or service. Required.
    ``host``
        The pod or machine. Three states: left as ``DETECT``, the operating system's host
        name is read at each establish (in Kubernetes, the pod name); given as text, that
        text is kept; given as ``None``, no host is sent.
    ``process``
        The role of this process or task, such as ``"parent"`` or ``"ingest"``.
    ``include_pid``
        Whether the operating system's process id is sent. It is detected, never given.
    ``parent_run_id``
        The run id of the run that started this process, so that a receiver can link a
        task's rows to its parent even when the task is killed. Transect reads no
        environment variable: the host passes it.

    A malformed value makes establish fail loudly. A detected host name or process id that
    cannot be read is left out and never fails establish.
    """

    def __init__(
        self,
        service: str,
        *,
        host: str | Literal[_Detect.DETECT] | None = DETECT,  # noqa: PYI011 -- the same.
        process: str | None = None,
        include_pid: bool = True,
        parent_run_id: str | None = None,
    ) -> None: ...

    service: Final[str]
    host: Final[str | Literal[_Detect.DETECT] | None]
    process: Final[str | None]
    include_pid: Final[bool]
    parent_run_id: Final[str | None]

# --------------------------------------------------------------------------------------
# Reporters
# --------------------------------------------------------------------------------------

@final
class Production:
    """The production reporter: rows are stored locally and pushed to a receiver.

    One run at a time writes the database files under a root folder and pushes them: the
    first to lock the folder. Every other run on the same root, in this process or in
    another, sends it its rows. When the writer ends, another run on that root takes its
    place, and pushes what the writer left. So establish the process that lives longest
    first.

    ``root``
        The folder every process of the application names, on a local disk. It is made if
        it is missing. A child that the writer forks and that starts no new program holds
        the folder's lock while it lives, so no other run can take the writer's place.
    ``endpoint``
        The receiver's address: an ``http`` URL with no user name, query or fragment.
        Establish does not contact it. If the receiver is down, rows are stored and pushes
        are tried again.
    ``producer``
        Who produced the rows. Its own object, so that this one stays small (ticket 43).
    ``final_push``
        Whether the end of establish waits, inside ``Config.shutdown_timeout``, for what is
        left to be pushed. It matters only to the run that writes the files: a run that
        sends its rows has nothing to push. Without it, the files stay under ``root`` for
        the next writer there.

    Nothing is checked here. Establish checks it, and fails loudly.
    """

    def __init__(
        self,
        *,
        root: str | PathLike[str],
        endpoint: str,
        producer: Producer,
        final_push: bool = True,
    ) -> None: ...

@final
class Fake:
    """The fake reporter, for an application's own tests: it stores and pushes nothing.

    Every write is checked exactly as in production, and the run records what became of
    it (``FakeRun.recorded_writes``). It has no queue limit, no data writer and no files,
    so a test that needs every submitted row uses it (ticket 40, "Test capture"). It takes
    no setting.
    """

    def __init__(self) -> None: ...

# --------------------------------------------------------------------------------------
# Tables
# --------------------------------------------------------------------------------------

# How a checker holds a call to the ``TypedDict`` of the thing it names. A table carries
# the signature of a write to it, and a scope the signature of opening a handle with it,
# each as a method application code never calls. ``Client.write`` and
# ``Confluence.get_client`` read the signature from their first argument, so a ``dict``
# written in place is checked against the table's or the scope's own ``TypedDict``.

class _Writable(Protocol[_WriteP]):
    """A table, as a write that names its own tenant sees it."""

    def _transect_write(self, *args: _WriteP.args, **kwargs: _WriteP.kwargs) -> None: ...

class _WritableBy(Protocol[_HandleT_contra, _WriteP]):
    """A table, as a write through a handle opened with the tenant ``_HandleT`` sees it."""

    def _transect_write_by(
        self, handle: _HandleT_contra, /, *args: _WriteP.args, **kwargs: _WriteP.kwargs
    ) -> None: ...

class _Opens(Protocol[_OpenP, _OpenedT_co]):
    def _transect_open(self, *args: _OpenP.args, **kwargs: _OpenP.kwargs) -> _OpenedT_co: ...

@final
class Scope(Generic[_TenantT]):
    """A declared tenant shape: what a handle opened with it must be given.

    ``Confluence.scope`` makes it, once, beside the tables. It exists for the type
    checker: a ``dict`` given to ``Confluence.get_client`` after a scope is checked
    against the scope's ``TypedDict``, and the handle that comes back remembers it. It
    stores nothing and reaches no rule of the specification.
    """

    def _transect_open(self, tenant: _TenantT, /) -> Client[_TenantT]:
        """What ``Confluence.get_client`` takes after this scope. Not for application code."""

@final
class Table(Generic[_RowT, _TableTenantT]):
    """A declared time series table: every accepted write adds a row.

    ``Confluence.time_series`` makes it. It lasts as long as its confluence, and nothing
    removes one. Its second parameter is its tenant's ``TypedDict``, or ``None`` for a
    tenant-free table.
    """

    namespace: Final[str]
    name: Final[str]
    component: Final[Component | None]

    # A write that names a tenant. A tenant-free table takes none.
    @overload
    def _transect_write(self: Table[_RowT, None], row: _RowT, /, *, tenant: Never) -> None: ...
    @overload
    def _transect_write(self: Table[_RowT, _TenantT], row: _RowT, /, *, tenant: _TenantT) -> None:
        """What ``Client.write`` takes after this table. Never called by application code."""
    # A write that names none: the handle's tenant must hold this table's levels. A
    # tenant-free table takes any handle.
    @overload
    def _transect_write_by(self: Table[_RowT, None], handle: object, row: _RowT, /) -> None: ...
    @overload
    def _transect_write_by(self: Table[_RowT, _TenantT], handle: _TenantT, row: _RowT, /) -> None:
        """What ``Client.write`` takes after this table. Never called by application code."""

@final
class KeyedTable(Generic[_KeyT, _ValueT, _TableTenantT]):
    """A declared keyed state table: a write replaces the value held for its key.

    ``Confluence.keyed_state`` makes it. Application code cannot remove an entry, only
    replace it: there are no deletes and no tombstones (``KeyedEntriesAreOnlyReplaced``).
    """

    namespace: Final[str]
    name: Final[str]
    component: Final[Component | None]

    @overload
    def _transect_write(
        self: KeyedTable[_KeyT, _ValueT, None], key: _KeyT, values: _ValueT, /, *, tenant: Never
    ) -> None: ...
    @overload
    def _transect_write(
        self: KeyedTable[_KeyT, _ValueT, _TenantT],
        key: _KeyT,
        values: _ValueT,
        /,
        *,
        tenant: _TenantT,
    ) -> None:
        """What ``Client.write`` takes after this table. Never called by application code."""
    @overload
    def _transect_write_by(
        self: KeyedTable[_KeyT, _ValueT, None], handle: object, key: _KeyT, values: _ValueT, /
    ) -> None: ...
    @overload
    def _transect_write_by(
        self: KeyedTable[_KeyT, _ValueT, _TenantT],
        handle: _TenantT,
        key: _KeyT,
        values: _ValueT,
        /,
    ) -> None:
        """What ``Client.write`` takes after this table. Never called by application code."""

# --------------------------------------------------------------------------------------
# Writing
# --------------------------------------------------------------------------------------

@final
class Client(Generic[_HandleT_co]):
    """A handle for one unit of work: a request, a job or a task.

    ``Confluence.get_client`` makes it. It binds a tenant and holds no rows. Its
    parameter is the ``TypedDict`` of the tenant it was opened with, or ``None``: a
    function that takes a handle says ``Client[OrgProject]``, or ``Client[object]`` for
    any handle. It is a block: once that has ended, a write through the handle is discarded
    and raises. Use a handle only in the thread or task that opened it: this is documented
    and not checked (``OneThreadOrTaskPerHandle``).
    """

    def __enter__(self) -> Client[_HandleT_co]: ...
    def __exit__(
        self,
        exc_type: type[BaseException] | None,
        exc: BaseException | None,
        traceback: TracebackType | None,
        /,
    ) -> None: ...
    # The signature that names a tenant comes first: pyright then words a wrong row as a
    # wrong row (measured).
    @overload
    def write(
        self, table: _Writable[_WriteP], /, *args: _WriteP.args, **kwargs: _WriteP.kwargs
    ) -> None: ...
    @overload
    def write(
        self,
        table: _WritableBy[_HandleT_co, _WriteP],
        /,
        *args: _WriteP.args,
        **kwargs: _WriteP.kwargs,
    ) -> None:
        """Offer one row. Never blocks, returns nothing, and raises only as said below.

        For a time series table::

            client.write(request_log, {"path": "/", "status": 200})

        For a keyed state table, the key and then the values::

            client.write(settings, {"name": "theme"}, {"value": "dark"})

        Either takes ``tenant=``, which replaces the handle's whole tenant for this write.
        A type checker checks each ``dict`` against the table's own ``TypedDict``. It also
        checks the tenant: a write that names none needs a handle whose tenant holds every
        level the table declares. A handle with more levels serves a table with fewer, and
        any handle serves a tenant-free table. At run time none of this is checked before
        the write is taken: the outcomes below are the whole of it.

        Exactly one outcome applies, checked in this order, and each write is counted once
        (``EveryWriteIsCountedOnce``):

        1. The handle's block has ended: ``discarded_client_closed``, and then
            ``ClientClosedError`` is raised.
        2. No run is in force: ``discarded_not_established``.
        3. Establish is ending: ``discarded_closing``.
        4. ``table`` is not a table of this handle's confluence: ``discarded_foreign_table``.
        5. A row that does not fit its table, a row that is not a ``dict``, the wrong number
            of ``dict``s for the table's kind, or, for a table that declares levels, a
            tenant that is no mapping: ``rejected_invalid``.
        6. More than ``Config.max_row_size`` bytes of values: ``rejected_oversize``. A
            ``Json`` value that holds more than that number of values and characters of text,
            all together, is too large whatever they are, and is not read to its end.
        7. The run's own thread has died: ``discarded_writer_stopped``.
        8. This run's queue has no room for the row: ``rejected_queue_full``. The rows
            that wait in it are kept.
        9. Otherwise ``accepted``.

        An accepted row is ``attributed`` when the tenant in force gives every level its
        table declares, ``unattributed`` when a level is missing, and ``untenanted`` for a
        tenant-free table. A level named on the write that the table does not declare is
        dropped and counted in ``tenant_dropped``. So is a tenant that is no mapping, for a
        tenant-free table.

        Besides ``ClientClosedError``, only Python itself raises: ``TypeError`` for a
        keyword this method does not have. A call with no argument at all is counted in
        ``discarded_foreign_table`` and returns.
        """

# --------------------------------------------------------------------------------------
# Runs
# --------------------------------------------------------------------------------------

class Run:
    """One establish. ``with confluence.establish(reporter) as run`` binds it."""

    id: Final[str]
    """The run id: a UUIDv7 in lower-case text. Add it to the application's own log events
    (``RunIdReturned``). A production run's rows carry it."""

Attribution: TypeAlias = Literal["attributed", "unattributed", "untenanted"]
"""How an accepted row is marked for tenancy."""

WriteOutcome: TypeAlias = Literal[
    "accepted",
    "rejected_invalid",
    "rejected_oversize",
    "rejected_queue_full",
    "discarded_closing",
    "discarded_client_closed",
    "discarded_foreign_table",
    "discarded_writer_stopped",
]
"""What became of one write made while a run was in force."""

@final
class RecordedWrite:
    """What a fake reporter keeps for one write (``FakeReporterRecords``)."""

    namespace: Final[str]
    name: Final[str]
    component: Final[Component | None]
    values: Final[Mapping[str, object]]
    """The values the write supplied, by column name. For a keyed state table, the key's
    columns and the values' columns together."""
    outcome: Final[WriteOutcome]
    attribution: Final[Attribution | None]
    """``None`` unless the write was accepted."""
    tenant: Final[Mapping[str, str]]
    """The levels stored with the row, in the table's declared order. Empty unless the row
    is ``attributed``."""
    tenant_dropped: Final[bool]
    """Whether an accepted write named a level its table does not declare."""

@final
class FakeRun(Run):
    """A run of the fake reporter."""

    @property
    def recorded_writes(self) -> Sequence[RecordedWrite]:
        """Every write made to a table while this run was in force, in the order made.

        Still readable after the block ends.
        """

# --------------------------------------------------------------------------------------
# Diagnostics
# --------------------------------------------------------------------------------------

PushStatus: TypeAlias = Literal["ok", "failing"]
"""``failing`` from a failed push until the next confirmation or refusal."""

WriterStatus: TypeAlias = Literal["running", "failing", "stopped"]
"""``failing`` from a failed store until a store succeeds; ``stopped`` is final."""

@final
class TableDiagnostics:
    """One table's counters within one run. They start at zero with the run."""

    namespace: Final[str]
    name: Final[str]
    accepted: Final[int]
    stored: Final[int]
    unattributed: Final[int]
    tenant_dropped: Final[int]
    rejected_queue_full: Final[int]
    rejected_oversize: Final[int]
    rejected_invalid: Final[int]
    discarded_writer_stopped: Final[int]
    lost_store_failed: Final[int]
    lost_shutdown: Final[int]
    lost_after_store: Final[int]
    purged: Final[int]
    queued_now: Final[int]

@final
class RunDiagnostics:
    """The latest run, while it is in force and after it ends (``RunDiagnostics``).

    A field that only a production run has is ``None`` for a fake run. A field about the
    files and their pushes is ``None`` too in a run whose ``role`` is ``sender``: the writer
    reports those. No counter of a run changes after the run has ended.
    """

    id: Final[str]
    role: Final[Literal["writer", "sender", "electing"] | None]
    """Whether this run writes the root folder's files, or sends its rows to the run that
    does. ``electing`` while it finds out, at the start and after a writer goes."""
    last_position: Final[int]
    """The highest position given to an accepted row; 0 before the first."""
    stored_position: Final[int]
    """At or below this position every row is stored, or lost and counted."""
    confirmed_position: Final[int]
    """The highest position of this run's rows in a file that a receiver confirmed. A run
    that sends its rows hears it from the writer."""
    oldest_queued_age: Final[timedelta | None]
    """Of the rows that this run accepted. In the writer it says nothing of those of senders."""
    last_store_at: Final[datetime | None]
    last_push_at: Final[datetime | None]
    push_status: Final[PushStatus | None]
    push_failures: Final[int | None]
    queued_now: Final[int | None]
    """Rows waiting in this run's queue. In the writer that is one queue for all: the
    rows of senders count here, and not in the writer's tables."""
    queue_capacity: Final[int | None]
    queued_bytes: Final[int | None]
    """The bytes of their values."""
    queue_byte_limit: Final[int | None]
    data_writer_status: Final[WriterStatus | None]
    local_database_size: Final[int | None]
    unreadable_databases: Final[int | None]
    swept_rows_lost: Final[int | None]
    """Lost rows of other runs, whose own counters no longer change."""
    tables: Final[Mapping[tuple[str, str], TableDiagnostics]]
    """By ``(namespace, name)``."""

@final
class Diagnostics:
    """A snapshot of what the client reports about itself (``Diagnostics``).

    The client reports through this and through the host's logs, and through nothing else
    (``TwoChannels``). A host can copy it into its own metrics.
    """

    discarded_not_established: Final[int]
    discarded_closing: Final[int]
    discarded_client_closed: Final[int]
    discarded_foreign_table: Final[int]
    """These four count writes discarded before they reach a table, since the confluence
    was made."""
    run: Final[RunDiagnostics | None]
    """The latest run, or ``None`` before the first establish."""

# --------------------------------------------------------------------------------------
# The confluence
# --------------------------------------------------------------------------------------

@final
class Confluence:
    """The object tables are declared against. Make one at import time and share it.

    Declaring a table and establishing fail loudly. Opening a handle and writing never
    fail and never block, whatever the state of the confluence (``NeverFailsNeverBlocks``).
    """

    def __init__(self, config: Config | None = None, /) -> None: ...
    @overload
    def time_series(
        self,
        row: type[_RowT],
        /,
        *,
        namespace: str,
        name: str,
        tenant: type[_TenantT],
        component: Component | None = None,
    ) -> Table[_RowT, _TenantT]: ...
    @overload
    def time_series(
        self,
        row: type[_RowT],
        /,
        *,
        namespace: str,
        name: str,
        tenant: None,
        component: Component | None = None,
    ) -> Table[_RowT, None]:
        """Declare a time series table whose columns are the fields of ``row``.

        ``namespace`` and ``name`` match ``[a-z][a-z0-9_]*``, 1 to 63 characters. Column
        names follow the same rule. ``tenant`` is a ``TypedDict`` whose fields are the
        table's tenant levels, in order, each a required ``str``; or ``None`` for a
        tenant-free table. It has no default: leaving it out is an error.

        Declaring the same namespace and name again with the same definition gives back
        the table that exists (``RedeclarationReturnsTheSameTable``). Any difference
        raises ``DeclarationError``.
        """

    @overload
    def keyed_state(
        self,
        key: type[_KeyT],
        values: type[_ValueT],
        /,
        *,
        namespace: str,
        name: str,
        tenant: type[_TenantT],
        component: Component | None = None,
    ) -> KeyedTable[_KeyT, _ValueT, _TenantT]: ...
    @overload
    def keyed_state(
        self,
        key: type[_KeyT],
        values: type[_ValueT],
        /,
        *,
        namespace: str,
        name: str,
        tenant: None,
        component: Component | None = None,
    ) -> KeyedTable[_KeyT, _ValueT, None]:
        """Declare a keyed state table: one value for each key, within each tenant.

        ``key`` has at least one field, every field required, none a ``float`` or
        ``Json``. Its field names differ from those of ``values`` and from the tenant
        levels. The rest is as for ``time_series``.
        """

    @overload
    def establish(self, reporter: Production, /) -> AbstractContextManager[Run]: ...
    @overload
    def establish(self, reporter: Fake, /) -> AbstractContextManager[FakeRun]:
        """Give this confluence a reporter for the length of a block. The block is the run.

        It is meant to be the top-level block of the process. When it ends, writes stop
        being accepted, queued rows are stored, and the whole end takes at most
        ``Config.shutdown_timeout``; rows still waiting then are counted as lost
        (``BoundedEndOfEstablish``). Transect installs no signal handler.

        For production, establish the process that lives longest first, so that it writes
        the files, and give every run on one root the same ``Config`` limits. See
        ``Production``.

        Raises ``EstablishError`` when the block is entered, and makes no run.
        """

    def scope(self, tenant: type[_TenantT], /) -> Scope[_TenantT]:
        """Declare the shape of a tenant that handles are opened with.

        ``tenant`` is a ``TypedDict`` whose fields are level names, each a ``str``. Declare
        it once, beside the tables; the same class may also be a table's ``tenant=``.
        Nothing is checked here and nothing is stored.
        """

    @overload
    def get_client(self) -> Client[None]: ...
    @overload
    def get_client(
        self,
        scope: _Opens[_OpenP, _OpenedT],
        /,
        *args: _OpenP.args,
        **kwargs: _OpenP.kwargs,
    ) -> _OpenedT:
        """Open a handle for one unit of work. Never fails and never blocks.

        With no argument the handle has no tenant. With a scope and then a ``dict``, the
        handle binds that tenant::

            with confluence.get_client(org_project, {"org": "o", "project": "p"}) as client:

        The tenant maps level names to values, and applies to every write through the
        handle that names no tenant of its own. One handle serves tables with different
        levels: each table takes the levels it declares and ignores the rest. A level
        whose value is ``""`` or ``None`` counts as missing. A type checker checks the
        ``dict`` against the scope's ``TypedDict``. At run time nothing is checked here:
        a tenant that does not fit shows in what becomes of each write.
        """

    def diagnostics(self) -> Diagnostics:
        """A snapshot of the counters and of the latest run. Never fails."""

# --------------------------------------------------------------------------------------
# Host log records
# --------------------------------------------------------------------------------------

LOGGER_NAME: Final = "transectpy"
"""The name of the logger every record goes through: ``logging.getLogger("transectpy")``.

The client installs no handler, not even a ``NullHandler``, so an application that sets up
no logging sees the records on standard error (ticket 38, "NullHandler"). Every record is
at WARNING. Its fields are attributes of the ``logging.LogRecord``, set through ``extra``,
and the classes below name them for each kind of record.

A production run logs on a thread of the client's own, so that no write waits for a
handler of the host. A handler that is slow can get the last records after the block has
ended. A fake run logs on the thread that writes or that leaves the block.
"""

FailureKind: TypeAlias = Literal[
    "queue_full",
    "oversize",
    "invalid",
    "store_failed",
    "shutdown",
    "writer_stopped",
    "after_store",
    "tenant_dropped",
]
"""A kind of lost data for one table, or of dropped tenant levels."""

LogPhase: TypeAlias = Literal["onset", "total"]
"""``onset`` for the first of a kind, logged at once; ``total`` when the run ends."""

class TableFailureLog(TypedDict):
    """The first loss of a kind for a table, and its total at the end (``OnsetThenTotal``)."""

    transect_event: Literal["table_failure"]
    transect_run_id: str
    transect_namespace: str
    transect_table: str
    transect_kind: FailureKind
    transect_phase: LogPhase
    transect_count: int

class SweptFileLog(TypedDict):
    """Rows of another run that were lost with a file this run deleted unconfirmed."""

    transect_event: Literal["swept_file_lost"]
    transect_run_id: str
    transect_source_run_id: str
    transect_tables: Sequence[str]
    transect_rows_lost: int

class UnreadableFileLog(TypedDict):
    """A database file that could not be opened. Logged once for each file and run."""

    transect_event: Literal["unreadable_file"]
    transect_run_id: str
    transect_source_run_id: str
    transect_file_number: int
    transect_reason: str

class RefusedFileLog(TypedDict):
    """A pushed file the receiver refused for good. Logged when the refusal arrives."""

    transect_event: Literal["refused_file"]
    transect_run_id: str
    transect_source_run_id: str
    transect_file_number: int
    transect_reason: str

class FailedPushLog(TypedDict):
    """The first failed push of a run, and the total when the run ends."""

    transect_event: Literal["failed_push"]
    transect_run_id: str
    transect_phase: LogPhase
    transect_count: int

class FailedDeleteLog(TypedDict):
    """The first failed delete of a run, and the total when the run ends."""

    transect_event: Literal["failed_delete"]
    transect_run_id: str
    transect_phase: LogPhase
    transect_count: int

class BrokenConnectionLog(TypedDict):
    """Two runs on a root did not understand each other, or the writer has no socket.

    Logged once in a run, with no count and no total (decision 0014).
    """

    transect_event: Literal["broken_connection"]
    transect_run_id: str
    transect_reason: str
