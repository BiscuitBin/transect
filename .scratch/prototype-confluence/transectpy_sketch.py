# PROTOTYPE, KEPT FOR THE RECORD. Read README.md beside it first: it says what
# this sketch is for, what it claims and where its claims end. Not runnable,
# not imported by anything, and not part of the package. It proposes and
# adopts nothing: the specification (docs/specs/transect-client.allium), the
# glossary, the stub, the crates and docs/project/open-decisions.md are
# unchanged by it, and it closes no open question.
"""The confluence as a Python user would meet it: interface and contract.

Every body is ``...``. Each docstring states the contract and cites the rule
or guarantee in ``docs/specs/transect-client.allium`` it comes from. Where the
specification leaves a question open, the sketch picks a concrete answer and
marks it ``# STRAWMAN (Q<n>)``, so there is something to react to. Where
the sketch departs from the specification itself, it marks the place
``# DIVERGES (D<n>)``; the divergence index below lists them.

Strawman index
==============

Each line says how the guess relates to the specification's interim position:

* [follows]  follows the specification's "until decided" wording;
* [fills]    fills the open part of an answer the specification calls settled;
* [departs]  departs from the "until decided" wording, or adds something it
             does not have;
* [guess]    the specification has no interim position to follow;
* [syntax]   a Python-surface choice the specification does not reach.

Q2   [departs] An empty tenant string counts as no tenant. The spec, until
               decided: a tenant is opaque and only an absent one is none.
Q3   [follows] Keyed-state writes do not coalesce: each takes a queue place,
               and a full queue refuses the arriving (latest) value.
Q5   [follows] No snapshot-state decorator: the spec gives that kind no
               write path.
Q6   [guess]   Databases earlier runs left at the location are left in place
               for the collector; ``Production.start`` neither deletes nor
               adopts them.
Q9/10 [syntax] A namespace is typed ``str``; a ``StrEnum`` member works and
               its ``.value`` is stored. The scenes use ``class Ns(StrEnum)``.
               Alternative: require a ``StrEnum``, which closes the set of
               namespaces per application.
Q16  [departs] ``Config(queue_capacity=10_000, max_row_size=64 * 1024)``,
               read from ``TRANSECT_QUEUE_CAPACITY`` and
               ``TRANSECT_MAX_ROW_SIZE`` when no Config is passed. The spec
               has no defaults and requires a deployment to supply both. No
               per-table override yet; a negative value raises at Config().
Q20  [departs] Table name: the class name snake-cased (``RequestLog`` ->
               ``request_log``); ``name=`` overrides it. Column names are the
               field names; a field starting with ``_`` or named ``tenant``
               is refused (collision with what the client adds). The spec,
               until decided: the only declarations refused are one that
               omits the tenant scope and one that conflicts with an earlier
               declaration.
Q20  [departs] Column mapping from annotations (the table above ``Json``);
               ``T | None = None`` makes a column optional; nothing converts.
               Any other annotation raises DeclarationError, a refusal the
               spec does not yet have. A ``datetime`` must be aware and UTC;
               a naive or non-UTC one is invalid.
Q20  [departs] A keyed table's key columns must be required, may not be
               ``float`` or ``Json`` (refused at declaration), and their
               order matters.
Q21  [guess]   Row size is the encoded size in bytes of the values the row
               supplies, in the client's own encoding (not
               ``sys.getsizeof``). The confluence measures it, the same way
               for every reporter.
Q23  [follows] Any establish on an inherited confluence is refused, by
               ``establish`` raising InheritedConfluence for every reporter
               (D3). If Q23 allows a fake there, only that check changes.
Q24  [fills]   A row whose table belongs to another confluence is
               ``discarded_foreign_table``, counted on the handle's
               confluence. The outcome and counter are this sketch's own.
Q26  [fills]   The wait for the batch in hand is bounded at a fixed 5 s,
               passed to ``Reporter.close`` as its deadline. At the bound the
               production reporter reports the batch ``lost_shutdown`` through
               ``report_loss`` (the confluence counts it), the writer thread
               is abandoned (daemon) and the claim on the location is
               released only when the process exits: until then a later run
               at that location in this process is refused LocationClaimed.
Q27  [follows] One handle may be shared across threads and asyncio tasks.
               ``async def`` code uses a plain ``with``: nothing blocks.
Q28/29 [follows] Counters are per run, start at zero, and diagnostics shows
               the latest run only.
Q30  [fills]   Once the data writer has died, a write is
               ``discarded_writer_stopped``, a per-table counter of this
               sketch's own; rows already queued stay queued and are counted
               ``lost_shutdown`` at the end of establish. The outcome is
               returned by ``Reporter.offer`` (D6), so it now comes after the
               invalid and oversize checks, not before them.
Q32  [guess]   No ``NullHandler`` on the ``"transectpy"`` logger: with no
               logging configured, Python's last-resort handler prints the
               WARNINGs to stderr, which is the point of them.
Q33  [follows] A dropped tenant is logged at WARNING.

Divergence index
================

Where the sketch departs from the specification itself, not from an
interim position on an open question. Each is marked ``# DIVERGES (D<n>)``
where it lands, so the specification can be updated to match, or the sketch
put back, once the shape is agreed. The reason for D1 to D6 is one: the
confluence, its handles, ``write`` and diagnostics should not know which
reporter they are working with, and nothing that uses them should come to
depend on ``Production`` or ``Fake``. D7 has a reason of its own: rows are
typed classes.

The maintainer's verdict (2026-12-01). At first D1, D2, D4, D5 and D6 were
marked to be carried into the specification, and D3, first sketched as
"each reporter holds all its own refusals", was given the split below on review
(Gemini 4 Neon) without a ruling on the specification. Later the same day,
after advice from Astra on Codex, the maintainer decided what the
specification takes, and ticket 25 under ``.scratch/client-spec/issues/``
carries it:

- D1 in a changed form: one establish event that takes the reporter.
  ``Run.location`` stays in the specification.
- D2 not carried: ``ReporterKind`` stays closed, and whether a host may supply
  a reporter of its own becomes an open question there.
- D3 as one guard: the production establish rule also requires a
  confluence that is not inherited. The specification names no refusal
  reason and no order between refusals.
- D4, D5 and D6 not carried: they are the structure of this binding.
- D7 left open.

So the entries below describe where this sketch departs from the
specification as it stood when the sketch was written. They are not a list
of changes the specification will take.

D1  One ``establish(reporter)``. A single ``HostEstablishes(host, confluence,
    reporter)`` replaces the spec's ``HostEstablishesProduction`` and
    ``HostEstablishesFake`` (surface Establishing). It binds the same
    ``Run`` for every reporter, which carries no location: in the spec
    ``Run.location`` is set for a production run; here it lives on
    ``Production``.
D2  The reporter is an open protocol, ``Reporter``. In the spec ``ReporterKind`` is the
    closed enum ``production | fake`` and its rules branch on ``run.reporter``.
    The two built-in reporters are the only supported implementations for now.
D3  The production reporter holds its own refusals (ForkedChild,
    LocationClaimed, StorageNotReady): the spec writes them into
    EstablishProductionReporter. ``establish`` keeps AlreadyEstablished and
    InheritedConfluence for every reporter, so the invariant
    InheritedConfluencesStayInert does not depend on any reporter honouring it
    (the protocol is open, D2); in the spec the inherited-confluence check
    is written into EstablishFakeReporter only. Precedence: AlreadyEstablished,
    InheritedConfluence, then the reporter's own. So a production establish on
    an inherited confluence raises InheritedConfluence, where the spec's
    rules would point to ForkedChild; the surface Establishing fixes no
    order between them.
D4  The fake's records live on the ``Fake`` object (``Fake.writes``), not
    on ``run.recorded_writes``, and only its latest run's are kept: each
    ``Fake.start`` clears them, as ``latest_run`` and RunDiagnostics keep
    only the latest run (Q29). The spec keeps every fake run's records.
    Both reporters may serve one run after another, so neither needs a refusal
    the spec does not have. One run at a time is a precondition the
    caller keeps: a ``Fake`` given to two overlapping runs is unguarded,
    where in the spec each run's records are its own.
D5  Diagnostics fields only one reporter has come from the reporter
    (``Reporter.diagnostics``). In the spec, RunDiagnostics lists
    ``data_writer.status`` and ``local_database_size`` "when run.reporter =
    production"; here they, the positions, ``oldest_queued_age``,
    ``last_store_at`` and the storage counters (``stored``, ``purged``,
    ``queued_now``) are whatever the reporter reports.
D6  Production-only outcomes are returned by the reporter (``Reporter.offer``). In
    the spec, ``requires: run.reporter = production`` sits in
    RefuseRowWhenQueueFull and AcceptRow, and AcceptRowOnFakeReporter is a rule
    of its own.
D7  A missing or unknown field raises ``TypeError`` in the row's
    constructor, before ``write`` runs, where RefuseInvalidRow gives such a
    row the outcome ``rejected_invalid``. Left open, and outside this
    sketch's scope (README.md). The maintainer's direction (2026-12-01): the
    client should not raise here, and the constructor should not be made
    lenient, which would confuse; the type checker should be enough, or the
    real client should take rows as something a type checker checks but
    that never fails at runtime, such as typed dictionaries. See THE COST OF
    TYPED CLASSES below.

THE COST OF TYPED CLASSES (DIVERGES (D7)). A missing or unknown field
raises ``TypeError`` when the row object is built, in application code,
before ``write`` runs. So ``rejected_invalid`` only ever covers a value of
the wrong type, and this is the one place the typed-class design raises
inside application code. The specification's NeverFailsNeverBlocks covers
``write``, not the row constructor, but its point, that telemetry never
breaks the application, reaches the constructor too. A type checker
reports a missing or unknown keyword before the code runs, so at runtime it
comes only from code the checker does not see, such as ``**kwargs`` built
from a dict. The row API is outside this sketch's scope; D7 records the
maintainer's direction. See ``test_missing_field_raises_before_write`` in
the test scene.
"""

from __future__ import annotations

import enum
import logging
from collections.abc import Callable, Iterator
from contextlib import contextmanager
from dataclasses import dataclass
from datetime import datetime
from pathlib import Path
from typing import Any, Generic, Protocol, TypeAlias, TypeVar

__all__ = [
    "AlreadyEstablished",
    "Attribution",
    "Client",
    "Config",
    "Confluence",
    "Reporter",
    "ReporterDiagnostics",
    "ReporterReport",
    "ReporterTableDiagnostics",
    "DecidedWrite",
    "DeclarationError",
    "Diagnostics",
    "EstablishError",
    "Fake",
    "ForkedChild",
    "InheritedConfluence",
    "Json",
    "LocationClaimed",
    "LossReport",
    "Production",
    "RecordedWrite",
    "ResolvedWrite",
    "Run",
    "RunContext",
    "RunDiagnostics",
    "StorageNotReady",
    "Table",
    "TableDiagnostics",
    "WriteOutcome",
]

Row = TypeVar("Row")

# The json column type. Any JSON-serialisable value; the reporter encodes it.
Json: TypeAlias = dict[str, "Json"] | list["Json"] | str | int | float | bool | None

# STRAWMAN (Q20): annotation -> column type. Nothing is converted at write
# time: an int in a float column, or a bool in an int column, is
# rejected_invalid (RefuseInvalidRow: "nothing is converted").
#
#   bool                 -> boolean
#   int                  -> integer
#   float                -> float
#   str                  -> text
#   bytes                -> bytes
#   datetime (aware UTC) -> timestamp   (a naive or non-UTC value is invalid)
#   Json                 -> json
#   T | None = None      -> the same type, optional (ColumnDefinition.required)
#
# Any other annotation raises DeclarationError at declaration.


# --------------------------------------------------------------------------
# Errors. Of the client's operations, only declaring and establishing raise
# (LoudFailure on the Declaring and Establishing surfaces). Opening a handle,
# closing one and writing never raise (Writing.NeverFailsNeverBlocks).
# Outside them: Config() and Confluence() raise ValueError for a negative or
# unreadable setting (STRAWMAN (Q16)), and a row's constructor raises
# TypeError for a missing or unknown field (DIVERGES (D7)).
# --------------------------------------------------------------------------


class DeclarationError(Exception):
    """A declaration was refused, and nothing changed (Declaring.LoudFailure).

    Raised for a declaration that repeats a namespace and name with any
    difference (RedeclarationReturnsTheSameTable) and, as a STRAWMAN (Q20),
    for an unmapped annotation, a reserved field name or a bad key.

    A declaration that omits the tenant scope (DeclareTable's first
    requires) is refused too, but it surfaces as Python's own TypeError for
    the missing keyword-only argument, so ``except DeclarationError`` does
    not catch it.
    """


class EstablishError(Exception):
    """An establish was refused and created no run (Establishing.LoudFailure).

    If the host catches it the confluence is as it was: inert if it had no
    run, still in its run if this establish was nested inside an open one.
    """


class AlreadyEstablished(EstablishError):
    """Nested inside an open establish (``requires: not confluence.has_run``).

    Raised by ``establish`` itself, for every reporter, before the reporter is
    called; checked first. One establish after another is fine; each is a
    new run.
    """


class ForkedChild(EstablishError):
    """``Production.start`` in a forked child, at any location
    (EstablishProductionReporter; invariant NoProductionRunInAForkedChild).

    DIVERGES (D3): raised by the production reporter, from ``RunContext``, not
    by establish.
    """


class InheritedConfluence(EstablishError):
    """An establish, with any reporter, on a confluence inherited across a fork
    (invariant InheritedConfluencesStayInert; STRAWMAN (Q23) follows the
    spec's "refused").

    DIVERGES (D3): raised by ``establish`` itself, after AlreadyEstablished
    and before the reporter is called, for every reporter. In the spec it is a
    requires of EstablishFakeReporter; a production establish there meets
    ForkedChild in EstablishProductionReporter instead.
    """


class LocationClaimed(EstablishError):
    """``Production.start`` when a live process already holds the location
    (Establishing.OneWriterProcessPerInstance). A dead process's claim never
    blocks the next start."""


class StorageNotReady(EstablishError):
    """``Production.start`` when the location cannot hold the local
    databases (``storage_ready``)."""


# --------------------------------------------------------------------------
# Configuration
# --------------------------------------------------------------------------


@dataclass(frozen=True, slots=True)
class Config:
    """Applies to every table declared against the confluence.

    The spec's ``config`` block: queue_capacity is rows one table's queue may
    hold; max_row_size is the largest row accepted (a row exactly this size
    is accepted). Each table takes the values in force when it is first
    declared (DeclareTable).

    STRAWMAN (Q16): these defaults, read from ``TRANSECT_QUEUE_CAPACITY`` and
    ``TRANSECT_MAX_ROW_SIZE`` when ``Confluence()`` is given no Config. A
    negative value raises ValueError here. No per-table override.
    """

    queue_capacity: int = 10_000
    # STRAWMAN (Q21): bytes of the row's encoded values, as the reporter writes them.
    max_row_size: int = 64 * 1024

    @classmethod
    def from_env(cls) -> Config: ...


# --------------------------------------------------------------------------
# Tables
# --------------------------------------------------------------------------


class Table(Generic[Row]):
    """What a declaration gives back. The decorated class *is* the table: it
    carries one of these as ``__transect_table__``, and ``write`` reads it
    from the row's class. Users do not build one.

    A Table lasts as long as its confluence; nothing removes one. A table
    declared while a run is in force is usable at once
    (OpenCountersForLateTable).
    """

    namespace: str          # the str value; a StrEnum member's .value
    name: str
    kind: str               # "time_series" | "keyed_state"
    tenant_scoped: bool
    columns: frozenset[tuple[str, str, bool]]   # (name, column type, required)
    key: tuple[str, ...]    # empty unless keyed_state; compared in order (Q20)
    capacity: int
    max_row_size: int


# --------------------------------------------------------------------------
# Writing
# --------------------------------------------------------------------------


class Client:
    """A handle for one unit of work: a request, a job or a task.

    It binds a tenant and holds no rows (entity ClientHandle). Opening and
    closing it never fail and never block, whatever the state of the
    confluence (OpenClientHandle, CloseClientHandle).

    STRAWMAN (Q27), following "until decided": one handle may be used from
    several threads or asyncio tasks at once (Writing.SharedHandle).
    """

    tenant: str | None

    def write(self, row: object, *, tenant: str | None = None) -> None:
        """Offer one row. Never raises, never blocks, returns nothing
        (Writing.NeverFailsNeverBlocks).

        The table is the row's class. The tenant is ``tenant`` if given,
        else the handle's (AcceptRow: ``bound = tenant ?? handle.tenant``).
        STRAWMAN (Q2): ``""`` counts as no tenant, here and in get_client.

        Exactly one outcome applies, checked in this order (the spec's
        matching order for writes), and each is counted once
        (EveryWriteIsCountedOnce). The confluence decides steps 1 to 5 the
        same way for every reporter, and tells the reporter about each decision it
        makes while a run is in force (``Reporter.observe``). Only a write that
        passes step 5 reaches the reporter (``Reporter.offer``), which returns the
        outcome from there on: the Q30 discard, step 6 or step 7
        (DIVERGES (D6)):

        1. The handle's block has ended -> ``discarded_client_closed``
           (confluence-wide counter; DiscardWriteThroughClosedHandle).
        2. No run is in force: never established, a refused establish, an
           ended one, or a forked child's copy -> counted in
           ``discarded_not_established`` (confluence-wide;
           DiscardWriteWithoutRun). There is no run, so no reporter is told and
           there is no WriteOutcome for it.
        3. Establish is ending -> ``discarded_closing`` (confluence-wide).
        -  STRAWMAN (Q24): the row's table was declared against another
           confluence -> ``discarded_foreign_table`` on this handle's
           confluence. Placed here, before the row is inspected.
        4. The row does not fit its table (a value of the wrong type;
           DIVERGES (D7): a missing or unknown field raises TypeError in
           the row's constructor, before write) ->
           ``rejected_invalid``. The row is refused whole (RefuseInvalidRow).
        5. Larger than the table's max_row_size -> ``rejected_oversize``.
        -  STRAWMAN (Q30): the reporter's data writer has died ->
           ``discarded_writer_stopped`` (per table). Returned by the reporter,
           so it now follows steps 4 and 5.
        6. The table's queue is full -> ``rejected_queue_full``. Other tables
           are unaffected: each has a queue of its own
           (RefuseRowWhenQueueFull). Whether a reporter has a queue bound is the
           reporter's affair; the built-in fake has none.
        7. Otherwise ``accepted``: the reporter takes it at once. The production
           reporter gives it the next position and stamps it with the client's
           clock (AcceptRow); the fake records it (AcceptRowOnFakeReporter).
           Application code does not supply a row's time; an event time is a
           declared column.

        Tenancy is resolved before the reporter sees the write, and counted only
        once the reporter has returned ``accepted``: the spec's queue-full rule
        counts no ``unattributed`` or ``tenant_dropped``, so neither does a
        refusal from the reporter. Tenancy of an accepted row (AcceptRow, enum
        Attribution):

        * tenant-scoped table, a tenant bound -> ``attributed`` to it;
        * tenant-scoped table, none bound -> kept, ``unattributed`` and
          counted; never attributed to any tenant;
        * tenant-free table -> ``untenanted``; the handle's tenant is simply
          not applied. Only a ``tenant=`` named *on this write* for a
          tenant-free table counts as ``tenant_dropped`` (counted and logged;
          the row is still accepted and stores no tenant).

        STRAWMAN (Q3), following "until decided": a keyed-state write takes a
        queue place like any other; there is no coalescing by key, so a full
        queue refuses the latest value.
        """
        ...


# --------------------------------------------------------------------------
# Runs
# --------------------------------------------------------------------------


class Run:
    """One establish: what ``with confluence.establish(reporter) as run`` binds.

    The same type for every reporter (DIVERGES (D1)). It carries only the run id;
    the location, if there is one, lives on the reporter (``Production``).

    The block is the run (Establishing @guidance: establish is a ``with``
    statement, meant to be the top-level block of the process). For the
    length of the block the reporter passed to establish does the reporter's work:
    the production reporter owns the one data writer thread and the local
    databases (Storing.OneDataWriter); the fake records.

    Leaving the block (BeginClosing):

    * writes stop being accepted (later ones are ``discarded_closing``, then
      ``discarded_not_established`` once the run has ended);
    * the confluence calls ``reporter.close(5.0)``. The production reporter discards
      everything still queued at once and reports it ``lost_shutdown``
      through ``report_loss``, so the confluence logs the onset as closing
      begins (DiscardQueuedRow, LogOnset); nothing waits for the queues
      (NothingWaitsAtTheEnd);
    * the batch in hand is finished within a bound. STRAWMAN (Q26): 5 s,
      fixed, passed as the deadline. At the bound the batch is reported
      ``lost_shutdown`` too, and the block exits anyway;
    * once ``close`` returns, the confluence keeps its ReporterReport's final
      snapshot and logs each open failure episode with its total
      (LogTotal).

    An exception leaving the block is not swallowed: closing runs, then it
    propagates.

    KilledProcessLosesUncounted: a kill, restart or power loss loses every
    row not yet stored, and nothing counts it.
    """

    id: str          # a UUIDv7


# --------------------------------------------------------------------------
# Reporters. ``establish`` takes one and does not ask which it is.
# DIVERGES (D1, D2): the spec has two establish events and a closed ReporterKind.
# --------------------------------------------------------------------------


@dataclass(frozen=True, slots=True)
class LossReport:
    """Rows a reporter lost that only the reporter could see, reported as they are
    lost through ``RunContext.report_loss``.

    ``kind`` is ``"store_failed"`` (TableCounters.lost_store_failed) or
    ``"shutdown"`` (TableCounters.lost_shutdown: rows discarded from the
    queues when closing begins, and a batch in hand given up at the
    deadline). The table is named by ``(namespace, name)``. Reporting each
    loss as it happens, ``close`` included, lets the confluence log its
    onset when the spec does (LogOnset), not when ``close`` returns.
    """

    namespace: str
    name: str
    kind: str
    count: int


@dataclass(frozen=True, slots=True)
class RunContext:
    """What the confluence tells a reporter when a run starts (``Reporter.start``)."""

    run_id: str                 # a UUIDv7, chosen by the confluence
    fork_child: bool            # this process is a forked child (process.fork_child)
    # The reporter calls this, from any of its threads, for each loss only it
    # sees. It never raises or blocks the reporter: the confluence counts the
    # loss at once and logs the onset of its episode (OnsetThenTotal), so the
    # host log stays the confluence's alone. How the log record reaches the
    # host's handlers without blocking or raising in the reporter's thread is
    # logging, outside this sketch's scope, and unresolved here. The sink is
    # live from ``start`` until ``close`` returns; a call after that is
    # ignored and changes nothing about the ended run. A reporter that loses
    # nothing, as the fake, never calls it.
    report_loss: Callable[[LossReport], None]


@dataclass(frozen=True, slots=True)
class ResolvedWrite:
    """A write the confluence has found valid, within size and resolved for
    tenancy: what ``Reporter.offer`` receives.

    ``attribution`` and ``tenant`` are what the write will be stored or
    recorded with if the reporter accepts it (AcceptRow). ``tenant_dropped`` is
    True when the write named a tenant for a tenant-free table.
    """

    table: Table[Any]
    row: object
    attribution: Attribution
    tenant: str | None
    tenant_dropped: bool


@dataclass(frozen=True, slots=True)
class DecidedWrite:
    """A write the confluence decided before any reporter saw it, while a run was
    in force: what ``Reporter.observe`` receives (the spec's WriteDecided).

    ``outcome`` is one of ``discarded_client_closed``, ``discarded_closing``,
    STRAWMAN (Q24) ``discarded_foreign_table``, ``rejected_invalid`` or
    ``rejected_oversize``. A write with no run in force is never observed:
    there is no reporter to tell.
    """

    table: Table[Any]
    row: object
    outcome: WriteOutcome


@dataclass(frozen=True, slots=True)
class ReporterReport:
    """What ``Reporter.close`` returns: the reporter's last snapshot. Its losses
    are not here: the reporter reported each through ``RunContext.report_loss``
    before ``close`` returned.

    ``final`` is the reporter's diagnostics once the batch in hand has been
    stored or given up. The confluence keeps it as the ended run's
    diagnostics (RunDiagnostics is kept after the run ends), so a reporter is
    never asked for diagnostics after ``close`` and a ``Production`` value
    can serve the next run.
    """

    final: ReporterDiagnostics


@dataclass(frozen=True, slots=True)
class ReporterTableDiagnostics:
    """One table's counters that only the reporter knows (part of
    ReporterDiagnostics; DIVERGES (D5)). Neither ``lost_store_failed`` nor
    ``lost_shutdown`` is here: the reporter reports each such loss through
    ``RunContext.report_loss`` and the confluence counts it."""

    stored: int
    purged: int
    queued_now: int


@dataclass(frozen=True, slots=True)
class ReporterDiagnostics:
    """What ``Reporter.diagnostics`` returns; merged into RunDiagnostics.

    DIVERGES (D5): in the spec these are fields of the run and its data
    writer, some listed "when run.reporter = production". Here they are whatever
    the reporter reports. The positions are here too, because a position is
    given only to a row the reporter accepts (AcceptRow), which only ``offer``
    knows. The fake reports zero positions, no stores, no writer status and
    no database size.
    """

    last_position: int
    stored_position: int
    confirmed_position: int
    oldest_queued_age: float | None          # seconds; None with nothing queued
    last_store_at: datetime | None
    data_writer_status: str | None           # running | failing | stopped; None if the reporter has no writer
    local_database_size: int | None          # bytes; None if the reporter has no databases
    tables: dict[tuple[str, str], ReporterTableDiagnostics]   # by (namespace, name)


class Reporter(Protocol):
    """What ``Confluence.establish`` calls. DIVERGES (D2): an open protocol,
    where the spec has the closed enum ``ReporterKind { production | fake }``.

    ``Production`` and ``Fake`` are its only supported implementations for
    now. The protocol is public so that nothing depending on the confluence
    has to name either of them, not as an invitation to write a third.

    A reporter may serve one run after another, one run at a time. Serving a
    run at a time is the caller's precondition, not something the reporter
    checks: giving a reporter that is still in a run to a second establish is
    a misuse whose effects are undefined (for ``Production`` the location
    claim refuses it anyway; for ``Fake`` see DIVERGES (D4)).

    For each run the confluence calls the reporter in this order: ``start``
    once, then ``offer``, ``observe`` and ``diagnostics`` any number of
    times, from any thread or asyncio task (STRAWMAN (Q27)), then ``close``
    once. The confluence, not the reporter, makes that order hold:

    * a write's admission (``Client.write`` steps 1 to 3) and its ``offer``
      are one step against the start of closing: once closing has begun no
      ``offer`` starts, and a write that has not yet been admitted is
      ``discarded_closing``;
    * ``close`` is called only after every ``offer`` already in flight has
      returned (``offer`` never blocks, so the wait is short);
    * ``observe`` and ``diagnostics`` may still arrive while ``close``
      runs, for writes made while establish is ending; one still in flight
      when ``close`` returns is dropped, and the write it describes is
      counted by the confluence all the same;
    * nothing is called after ``close`` returns: its ReporterReport carries the
      final snapshot, and the next run's ``start`` comes after it.

    A refused ``start`` gets no ``close``, and leaves nothing running and no
    sink in use. ``offer``, ``observe``, ``diagnostics`` and ``close``
    inherit the write guarantee (Writing.NeverFailsNeverBlocks): none may
    raise or block (``close`` waits only up to its deadline). So an
    exception leaving the establish block propagates unmasked once closing
    is done.

    The confluence owns the host log. A reporter reports a loss only it can see
    (``lost_store_failed``, ``lost_shutdown``) as it happens, through
    ``RunContext.report_loss``, during ``close`` too, and the confluence
    counts it and logs the onset (OnsetThenTotal). A reporter never logs to
    ``"transectpy"`` itself.
    """

    def start(self, ctx: RunContext) -> None:
        """Begin the run, or raise an EstablishError and create none.

        Called only once ``establish`` has found no run in force and the
        confluence not inherited, so neither ``AlreadyEstablished`` nor
        ``InheritedConfluence`` comes from here. A refusal leaves the reporter
        as it was (DIVERGES (D3): a reporter holds the refusals that are its
        own).
        """
        ...

    def offer(self, write: ResolvedWrite) -> WriteOutcome:
        """Take one write the confluence found valid, within size and
        resolved for tenancy. Returns ``accepted``, ``rejected_queue_full`` or
        STRAWMAN (Q30) ``discarded_writer_stopped`` (DIVERGES (D6)). Never
        raises, never blocks."""
        ...

    def observe(self, write: DecidedWrite) -> None:
        """Be told of a write the confluence decided before the reporter saw it.
        Never raises, never blocks."""
        ...

    def close(self, deadline: float) -> ReporterReport:
        """End the run, waiting at most ``deadline`` seconds for work in hand
        (STRAWMAN (Q26): the confluence passes 5.0), and return the final
        snapshot. Every loss, the queues discarded at once included, is
        reported through ``report_loss`` before it returns. Never raises.

        STRAWMAN (Q26): a batch still in hand at the deadline is reported
        ``lost_shutdown`` once, before ``close`` returns, and the writer is
        abandoned. Anything the abandoned writer does afterwards changes
        nothing the confluence counted: its late calls to ``report_loss`` are
        ignored. Whether rows it stores after the bound may later be handed
        over is not settled here."""
        ...

    def diagnostics(self) -> ReporterDiagnostics:
        """A frozen snapshot of what only the reporter knows (DIVERGES (D5)).
        Never raises, never blocks."""
        ...


@dataclass(frozen=True, slots=True)
class Production:
    """The production reporter at ``location``: a data writer thread, local
    databases, a bounded queue per table (EstablishProductionReporter,
    StartDataWriter).

    A frozen value. It may be passed to one establish after another; each
    run starts its own data writer. The value names the location and holds
    no run: the run's writer thread, queues and claim are held for it from
    ``start`` to ``close`` (how is the body's affair, not the contract's).
    One exception, STRAWMAN (Q26): after a ``close`` that hits its deadline,
    the abandoned writer keeps the claim until the process exits, so a later
    run at the same location in this process is refused LocationClaimed.

    ``start`` raises, creating no run (DIVERGES (D3)), the first of these
    that applies, in the order EstablishProductionReporter lists its requires:

    * ForkedChild, in a forked child, at any location;
    * LocationClaimed, when a live process holds ``location``;
    * StorageNotReady, when ``location`` cannot hold the databases.

    STRAWMAN (Q6): databases earlier runs left at ``location`` are left in
    place for the collector to finish; this run writes its own.

    ``offer`` returns ``accepted``, ``rejected_queue_full`` or, STRAWMAN
    (Q30), ``discarded_writer_stopped`` (AcceptRow, RefuseRowWhenQueueFull;
    DIVERGES (D6)). ``observe`` ignores what it is told.
    """

    location: Path

    def start(self, ctx: RunContext) -> None: ...
    def offer(self, write: ResolvedWrite) -> WriteOutcome: ...
    def observe(self, write: DecidedWrite) -> None: ...
    def close(self, deadline: float) -> ReporterReport: ...
    def diagnostics(self) -> ReporterDiagnostics: ...


class Fake:
    """The fake reporter: records every write of its latest run for a test to
    read (EstablishFakeReporter, FakeReporterRecords).

    The confluence applies the same declaration, row and tenant rules as for
    production, max_row_size included, before the fake sees a write. No
    location, no data writer, no local databases, no queue bound. It is the
    only fake: nothing fails a write in place.

    DIVERGES (D4): the records live here, not on the run, and only the
    latest run's are kept. A ``Fake`` may serve one run after another;
    each ``start`` clears its records. Giving one ``Fake`` to two
    confluences whose runs overlap breaks the protocol's one-run-at-a-time
    precondition, and nothing guards against it: the second ``start``
    clears the first run's records, the writes of both runs land in one
    list, and what follows is undefined.

    ``start`` has no refusal of its own: ``establish`` refuses an inherited
    confluence before the fake is asked (DIVERGES (D3)), and a confluence a
    forked child created for itself may be given one.

    ``offer`` records the write as accepted and returns ``accepted``
    (AcceptRowOnFakeReporter). ``observe`` records the write with its outcome
    (FakeReporterRecordsWrite).
    """

    def __init__(self) -> None: ...

    @property
    def writes(self) -> list[RecordedWrite]:
        """Every write made while this fake's latest run was in force, in
        order, with its outcome, including writes discarded because their
        handle had closed or establish was ending, and STRAWMAN (Q24)
        foreign-table writes. A write made with no run in force is not here:
        no reporter was told of it. Still readable after the block ends, until
        the next ``start`` clears it (DIVERGES (D4))."""
        ...

    def start(self, ctx: RunContext) -> None: ...
    def offer(self, write: ResolvedWrite) -> WriteOutcome: ...
    def observe(self, write: DecidedWrite) -> None: ...
    def close(self, deadline: float) -> ReporterReport: ...
    def diagnostics(self) -> ReporterDiagnostics: ...


class WriteOutcome(enum.StrEnum):
    """What became of one write (enum WriteOutcome)."""

    ACCEPTED = "accepted"
    REJECTED_INVALID = "rejected_invalid"
    REJECTED_OVERSIZE = "rejected_oversize"
    # DIVERGES (D6): returned by the reporter's offer; the built-in fake never does.
    REJECTED_QUEUE_FULL = "rejected_queue_full"
    DISCARDED_CLOSING = "discarded_closing"
    DISCARDED_CLIENT_CLOSED = "discarded_client_closed"
    # Not in the spec's enum: this sketch's additions.
    DISCARDED_FOREIGN_TABLE = "discarded_foreign_table"     # STRAWMAN (Q24)
    DISCARDED_WRITER_STOPPED = "discarded_writer_stopped"   # STRAWMAN (Q30); from offer, D6


class Attribution(enum.StrEnum):
    """How an accepted row is marked for tenancy (enum Attribution)."""

    ATTRIBUTED = "attributed"
    UNATTRIBUTED = "unattributed"
    UNTENANTED = "untenanted"


@dataclass(frozen=True, slots=True)
class RecordedWrite:
    """One write a fake reporter recorded (entity RecordedWrite), read from
    ``Fake.writes`` (DIVERGES (D4): not from ``run.recorded_writes``).

    ``attribution`` and ``tenant`` are what an *accepted* write resolved to,
    and None for every other outcome. ``tenant_dropped`` is True when an
    accepted write named a tenant for a tenant-free table, and False for
    every write not accepted, so a test can assert that none did.
    """

    table: Table[Any]
    row: object
    outcome: WriteOutcome
    attribution: Attribution | None
    tenant: str | None
    tenant_dropped: bool


# --------------------------------------------------------------------------
# Diagnostics: the in-process snapshot. With the host's logs, the only two
# channels the client reports through (Diagnostics.TwoChannels).
# --------------------------------------------------------------------------


@dataclass(frozen=True, slots=True)
class TableDiagnostics:
    """One table's counters in the latest run (entity TableCounters).

    STRAWMAN (Q28), following "until decided": per run, from zero.

    The confluence counts ``accepted``, ``unattributed``, ``tenant_dropped``,
    the rejections and ``discarded_writer_stopped``, the same way for every
    reporter, from its own checks and from what ``offer`` returns; and
    ``lost_store_failed`` and ``lost_shutdown`` from what the reporter reports
    through ``RunContext.report_loss``. ``stored``, ``purged`` and
    ``queued_now`` come from the reporter's ReporterTableDiagnostics (DIVERGES
    (D5)); the fake reports zero for each and loses nothing.
    """

    namespace: str
    name: str
    accepted: int
    stored: int
    unattributed: int
    tenant_dropped: int
    rejected_queue_full: int
    rejected_oversize: int
    rejected_invalid: int
    lost_store_failed: int
    lost_shutdown: int
    purged: int
    queued_now: int
    capacity: int
    discarded_writer_stopped: int   # STRAWMAN (Q30): not in the spec


@dataclass(frozen=True, slots=True)
class RunDiagnostics:
    """The latest run, kept after it ends (surface RunDiagnostics).

    STRAWMAN (Q29), following "until decided": the latest run only.

    The same type for every reporter. ``id`` is the confluence's; every other
    run-level field is copied from the reporter's ReporterDiagnostics, from
    ``Reporter.diagnostics`` while the run is in force and from the ReporterReport's
    ``final`` once it has ended (DIVERGES (D5)). The per-table counters are
    merged in ``tables``.
    """

    id: str
    last_position: int                       # from the reporter (D5)
    stored_position: int                     # from the reporter (D5)
    confirmed_position: int                  # from the reporter (D5)
    oldest_queued_age: float | None          # from the reporter (D5); seconds; None with nothing queued
    last_store_at: datetime | None           # from the reporter (D5)
    data_writer_status: str | None           # from the reporter (D5); None if it has no writer, as the fake
    local_database_size: int | None          # from the reporter (D5); None if it has no databases, as the fake
    tables: tuple[TableDiagnostics, ...]


@dataclass(frozen=True, slots=True)
class Diagnostics:
    """A frozen snapshot (surface Diagnostics). Taking one never blocks."""

    # Since the confluence was created: writes discarded before reaching a table.
    discarded_not_established: int
    discarded_closing: int
    discarded_client_closed: int
    discarded_foreign_table: int             # STRAWMAN (Q24): not in the spec
    run: RunDiagnostics | None               # None before the first establish


# --------------------------------------------------------------------------
# The confluence
# --------------------------------------------------------------------------


class Confluence:
    """The object tables are declared against. Create one at module scope
    (CreateConfluence); a process may have several, each independent.

    Logs (surface HostLog): records go to the ``"transectpy"`` logger,
    structured through ``extra=`` (namespace, table, kind, phase, count). The
    client installs no handlers; STRAWMAN (Q32): not even a NullHandler. Lost
    data and, STRAWMAN (Q33), a dropped tenant are WARNING. Per table and
    kind of failure, the first occurrence is logged at once (onset) and the
    total once establish ends (OnsetThenTotal). Until Q22 is decided,
    ``unattributed`` and the confluence-wide discards are counted, not logged.

    Forking (ForkCopiesConfluence): a forked child's copy carries the
    declarations and open handles, and no run. It is inert: every write is
    ``discarded_not_established``, and establish on it raises
    InheritedConfluence, whatever the reporter (DIVERGES (D3)). A confluence the
    child creates for itself may run a ``Fake``; ``Production`` refuses it
    with ForkedChild.

    Hand-over (surface HandOver) has no API. Once stored, the client pushes
    to the collector the run id, ``last_position``, each table's definition,
    and the stored rows at or below the stored position and not yet
    confirmed (with position, observed time, attribution, tenant and
    values); nothing above the stored position is offered, which keeps a
    row stored later from having a lower position than one already handed
    over. A keyed table sends one row per slot, its latest value. Delivery
    is at least once, a repeat carries the same position, and positions only
    increase within a run. The collector confirms a position, and the
    client may then purge rows at or below it; a keyed value only while no
    newer value for its slot exists (PurgeRow).
    The on-disk form is private (PrivateOnDiskForm).
    """

    def __init__(self, config: Config | None = None) -> None:
        """STRAWMAN (Q16): ``config=None`` reads ``Config.from_env()``."""
        ...

    # -- Declaring ---------------------------------------------------------

    def time_series(
        self,
        namespace: str,
        *,
        tenant_scoped: bool,
        name: str | None = None,
    ) -> Callable[[type[Row]], type[Row]]:
        """Declare an append-only table from a class (DeclareTable).

        ``tenant_scoped`` is keyword-only and has no default, because the
        spec refuses a declaration that omits the scope
        (invariant DeclaredTablesStateTheirTenantScope). Python reports the
        omission as a TypeError at import, which is loud enough.

        The class becomes a frozen, slotted dataclass, and that class is the
        table: ``write`` reads the table from the row's class.

        RedeclarationReturnsTheSameTable: a declaration whose definition is
        identical to an existing one returns the class already registered.
        Identical means namespace, name, kind, tenant scope, the column
        *set* (each column's name, type and required flag) and the key in
        written order. That holds for a second class object too, as after a
        module reload. Any difference raises DeclarationError.

        STRAWMAN (Q9/Q10): ``namespace`` is ``str``; a StrEnum member's
        ``.value`` is stored. STRAWMAN (Q20): ``name`` defaults to the class
        name snake-cased.
        """
        ...

    def keyed_state(
        self,
        namespace: str,
        *,
        key: tuple[str, ...] | str,
        tenant_scoped: bool,
        name: str | None = None,
    ) -> Callable[[type[Row]], type[Row]]:
        """Declare a table that holds the latest value per key.

        As ``time_series``, plus ``key``: the field names that form the key,
        which must be required columns. No delete, no tombstones; each value
        records when it was last written (TableKind). A tenant-scoped keyed
        table holds the latest value per tenant and key, and its
        unattributed rows form a group of their own (Row.shares_slot_with).
        Only the latest value per slot is handed over (LatestValuePerKey).

        STRAWMAN (Q20): key order matters, and a key column may be any type
        but ``float`` and ``Json``.
        """
        ...

    # STRAWMAN (Q5), following "until decided": no snapshot_state decorator.

    # -- Establishing ------------------------------------------------------

    # DIVERGES (D1): one establish for every reporter, the spec's
    # HostEstablishesProduction and HostEstablishesFake made one.
    @contextmanager
    def establish(self, reporter: Reporter) -> Iterator[Run]:
        """Run ``reporter`` for the length of the block: ``Production(location)``
        in a deployment, ``Fake()`` in a test. Establish does not ask which
        it was given, and binds the same ``Run`` for both (DIVERGES (D1,
        D2)).

        Raises, creating no run:

        * AlreadyEstablished, nested inside an open establish, checked
          here first;
        * InheritedConfluence, on a confluence inherited across a fork,
          checked here next, for every reporter (DIVERGES (D3));
        * whatever EstablishError ``reporter.start`` raises: see ``Production``
          and ``Fake`` for theirs.

        The confluence decides what it can for every reporter (``Client.write``
        steps 1 to 5), keeps the counters and failure episodes and writes
        the host log; the reporter does the rest. See ``Run`` for what leaving
        the block does.
        """
        ...

    # -- Writing -----------------------------------------------------------

    @contextmanager
    def get_client(self, tenant: str | None = None) -> Iterator[Client]:
        """Open a handle for one unit of work; it closes when the block ends.

        Never fails and never blocks, with or without a run in force
        (OpenClientHandle). A handle kept past its block still accepts
        ``write`` calls, which are discarded and counted
        ``discarded_client_closed``.

        STRAWMAN (Q27): ``async def`` code uses this plain ``with`` too.
        STRAWMAN (Q2): ``tenant=""`` is no tenant.
        """
        ...

    # -- Diagnostics -------------------------------------------------------

    def diagnostics(self) -> Diagnostics:
        """A frozen snapshot of the counters (surfaces Diagnostics and
        RunDiagnostics), with the reporter's own snapshot merged in
        (DIVERGES (D5)). Never raises, never blocks."""
        ...


# The logger the client writes to. Shown so the host knows the name to
# configure; the client never attaches a handler to it (StandardFacade).
_logger = logging.getLogger("transectpy")
