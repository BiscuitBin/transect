# Copyright 2026 Steven Cutting
"""Surface Establishing: the block that is a run."""

import multiprocessing
import os
import subprocess
import sys
import threading
import time
import uuid
from datetime import UTC, datetime, timedelta
from functools import partial
from pathlib import Path
from typing import TypedDict, cast

import pytest
from receiver import Receiver
from support import NO_RECEIVER, Event, OrgProject, offline, online, run_of, stored, until
from transectpy import (
    Config,
    Confluence,
    EstablishError,
    Fake,
    Json,
    Producer,
    Production,
    Scope,
    Table,
)

UUID_VERSION = 7


def test_establish_yields_the_run_and_its_id(confluence: Confluence) -> None:
    """RunIdReturned: a lower-case UUIDv7, the same id the snapshot shows."""
    with confluence.establish(Fake()) as run:
        assert uuid.UUID(run.id).version == UUID_VERSION
        assert run.id == str(uuid.UUID(run.id))
        snapshot = confluence.diagnostics().run
        assert snapshot is not None
        assert snapshot.id == run.id


def test_one_establish_after_another_is_a_new_run(confluence: Confluence) -> None:
    """Each establish has a run id of its own."""
    with confluence.establish(Fake()) as first:
        pass
    with confluence.establish(Fake()) as second:
        pass
    assert first.id != second.id


def test_a_nested_establish_is_refused_and_the_outer_run_stays(
    confluence: Confluence, plain: Table[Event, None]
) -> None:
    """Establishing.LoudFailure: if the host catches a refusal, the confluence is as it was."""
    with confluence.establish(Fake()) as outer:
        with pytest.raises(EstablishError), confluence.establish(Fake()):
            pass
        with confluence.get_client() as client:
            client.write(plain, {"name": "n", "size": 1})
        assert len(outer.recorded_writes) == 1


def test_a_block_entered_twice_is_refused_and_ends_as_it_would_have(
    confluence: Confluence, root: Path
) -> None:
    """Establishing.LoudFailure: the outer block still ends the thread that it started."""
    before = threading.active_count()
    block = confluence.establish(offline(root))
    with block:
        with pytest.raises(EstablishError), block:
            pass
        assert threading.active_count() == before + 1
    assert threading.active_count() == before


def test_what_is_no_reporter_is_refused(confluence: Confluence) -> None:
    """Establishing.LoudFailure: like every other mistake, when the block is entered."""
    block = confluence.establish(cast("Fake", "a reporter"))
    with pytest.raises(EstablishError), block:
        pass
    assert confluence.diagnostics().run is None


@pytest.mark.parametrize(
    "endpoint",
    [
        "",
        "collector:8080",
        "https://collector",
        "http://user@collector",
        "http://collector/?q=1",
        "http://collector/#f",
    ],
)
def test_a_bad_endpoint_is_refused(confluence: Confluence, root: Path, endpoint: str) -> None:
    """valid_endpoint: an http URL with no user name, query or fragment."""
    with (
        pytest.raises(EstablishError),
        confluence.establish(Production(root=root, endpoint=endpoint, producer=Producer("tests"))),
    ):
        pass
    assert confluence.diagnostics().run is None


@pytest.mark.parametrize(
    "producer",
    [
        Producer(""),
        Producer("svc", host=""),
        Producer("svc", process="a\x00b"),
        Producer("svc", parent_run_id="NOT-A-RUN-ID"),
    ],
)
def test_a_malformed_producer_setting_is_refused(
    confluence: Confluence, root: Path, producer: Producer
) -> None:
    """ProducerSettings.is_valid (ticket 43, "Bad optional")."""
    with (
        pytest.raises(EstablishError),
        confluence.establish(Production(root=root, endpoint=NO_RECEIVER, producer=producer)),
    ):
        pass


def test_establish_does_not_contact_the_receiver(
    confluence: Confluence, root: Path, receiver: Receiver
) -> None:
    """The first request is a push. So a receiver that is down does not fail establish."""
    with confluence.establish(online(root, receiver)) as run:
        assert root.is_dir()
        assert run_of(confluence).id == run.id
        until(lambda: run_of(confluence).role == "writer")
        assert receiver.most_at_once() == 0
    receiver.go_down()
    with confluence.establish(online(root, receiver)):
        pass


def test_one_run_on_a_root_writes_and_the_others_send_to_it(root: Path) -> None:
    """Decision 0014: the runs share one writer, whose files are named for it.

    It takes the place of the approved test_each_run_gets_its_own_folder_under_the_root.
    """
    first, second = Confluence(), Confluence()
    tables = [
        c.time_series(Event, namespace="app", name="plain", tenant=None) for c in (first, second)
    ]
    with first.establish(offline(root)) as writer:
        until(lambda: run_of(first).role == "writer")
        with second.establish(offline(root)):
            for confluence, table in zip((first, second), tables, strict=True):
                with confluence.get_client() as client:
                    client.write(table, {"name": "n", "size": 1})
            until(partial(stored, second))
            sender = run_of(second)
            assert sender.role == "sender"
            assert [
                sender.push_status,
                sender.push_failures,
                sender.last_push_at,
                sender.local_database_size,
                sender.unreadable_databases,
                sender.swept_rows_lost,
            ] == [None] * 6
    assert {file.name.split(".")[0] for file in root.glob("*.duckdb")} == {writer.id}


def test_the_end_of_establish_is_bounded(root: Path, small: Config) -> None:
    """BoundedEndOfEstablish: shutdown_timeout, a second here, ends a push that cannot succeed."""
    confluence = Confluence(small)
    plain = confluence.time_series(Event, namespace="app", name="plain", tenant=None)
    with confluence.establish(offline(root, final_push=True)):
        with confluence.get_client() as client:
            client.write(plain, {"name": "n", "size": 1})
        start = time.monotonic()
    assert timedelta(seconds=0.5) < timedelta(seconds=time.monotonic() - start)
    assert timedelta(seconds=time.monotonic() - start) < timedelta(seconds=2.5)


def _establish_in_child(
    root: str, results: "multiprocessing.Queue[str]", inherited: Confluence
) -> None:
    production = Production(root=root, endpoint=NO_RECEIVER, producer=Producer("tests"))
    for name, target in (("inherited", inherited), ("own", Confluence())):
        try:
            with target.establish(production):
                results.put(f"{name}: established")
        except EstablishError:
            results.put(f"{name}: refused")
    try:
        with Confluence().establish(Fake()):
            results.put("own fake: established")
    except EstablishError:
        results.put("own fake: refused")
    try:
        with inherited.establish(Fake()):
            results.put("inherited fake: established")
    except EstablishError:
        results.put("inherited fake: refused")


@pytest.mark.skipif(not hasattr(os, "fork"), reason="needs fork")
def test_a_forked_child_cannot_establish_production(confluence: Confluence, root: Path) -> None:
    """Decision 0013, "What happens when the host forks".

    A production establish in a forked child fails loudly, whatever root it names; a fake is
    refused on the inherited copy and allowed on a confluence the child makes for itself.
    """
    context = multiprocessing.get_context("fork")
    results: multiprocessing.Queue[str] = context.Queue()
    child = context.Process(target=_establish_in_child, args=(str(root), results, confluence))
    child.start()
    child.join(10)
    assert sorted(results.get(timeout=1) for _ in range(4)) == [
        "inherited fake: refused",
        "inherited: refused",
        "own fake: established",
        "own: refused",
    ]


def test_the_copy_in_a_forked_child_discards_writes(
    confluence: Confluence, events: Table[Event, OrgProject], org_project: Scope[OrgProject]
) -> None:
    """ForkCopiesConfluence; InheritedConfluenceCarriesState.

    The copy has no run, so a write through it is discarded and counted.
    """
    context = multiprocessing.get_context("fork")
    results: multiprocessing.Queue[int] = context.Queue()

    def child() -> None:
        with confluence.get_client(org_project, {"org": "o", "project": "p"}) as client:
            client.write(events, {"name": "n", "size": 1})
        results.put(confluence.diagnostics().discarded_not_established)

    with confluence.establish(Fake()):
        process = context.Process(target=child)
        process.start()
        process.join(10)
    assert results.get(timeout=1) == 1


def test_a_subprocess_is_not_a_forked_child(root: Path, receiver: Receiver) -> None:
    """Ticket 39, "Fork wording": a subprocess that has started a new program may establish."""
    program = (
        "import sys\n"
        "from transectpy import Confluence, Producer, Production\n"
        "root, endpoint = sys.argv[1:]\n"
        "reporter = Production(root=root, endpoint=endpoint, producer=Producer('tests'))\n"
        "with Confluence().establish(reporter) as run:\n"
        "    print(run.id)\n"
    )
    done = subprocess.run(  # noqa: S603 -- this interpreter and the program above.
        [sys.executable, "-c", program, str(root), receiver.endpoint],
        capture_output=True,
        text=True,
        check=True,
    )
    assert uuid.UUID(done.stdout.strip()).version == UUID_VERSION


def test_an_error_in_the_block_comes_out_as_it_was(confluence: Confluence, root: Path) -> None:
    """The end of a run neither hides what the host raised nor adds to it."""
    cause = KeyError("the cause")
    error = ValueError("the host's own")

    def fail() -> None:
        with confluence.establish(offline(root)):
            raise error from cause

    with pytest.raises(ValueError, match="the host's own") as raised:
        fail()
    assert raised.value is error
    assert (error.__cause__, error.__context__) == (cause, None)


class EveryType(TypedDict):
    """A column of each type."""

    flag: bool
    count: int
    ratio: float
    label: str
    blob: bytes
    at: datetime
    doc: Json


def test_a_production_run_stores_a_row_of_every_type(confluence: Confluence, root: Path) -> None:
    """The MVP sentence up to the push: the row is in a closed file when the block ends."""
    table = confluence.time_series(EveryType, namespace="app", name="typed", tenant=None)
    with confluence.establish(offline(root)) as run, confluence.get_client() as client:
        client.write(
            table,
            {
                "flag": True,
                "count": -1,
                "ratio": 0.5,
                "label": "text \x00",
                "blob": b"\x00\xff",
                "at": datetime(1969, 7, 20, tzinfo=UTC),
                "doc": {"b": [1, None, {}], "a": "x"},
            },
        )
    ended = run_of(confluence)
    counted = ended.tables["app", "typed"]
    assert (counted.accepted, counted.stored, counted.queued_now) == (1, 1, 0)
    assert (ended.last_position, ended.stored_position, ended.confirmed_position) == (1, 1, 0)
    assert ended.last_store_at is not None
    assert datetime.now(UTC) - ended.last_store_at < timedelta(minutes=1)
    assert [file.name for file in root.glob("*.duckdb*")] == [f"{run.id}.00000001.duckdb"]


IMPORT = """
import logging, os, signal, sys, threading
from datetime import timedelta
from typing import TypedDict
from transectpy import Config, Confluence, EstablishError, Fake, Producer, Production

class Event(TypedDict):
    name: str
    size: int

reporter = Production(
    root=sys.argv[1], endpoint="http://127.0.0.1:1", producer=Producer("tests"), final_push=False
)
patient = Config(shutdown_timeout=timedelta(seconds=30))
"""
DECLARE = """
confluence = Confluence(patient)
events = confluence.time_series(Event, namespace="app", name="plain", tenant=None)
"""


def run_program(program: str, root: Path, start: str = IMPORT + DECLARE) -> str:
    """Run a program in an interpreter of its own, with a table and a reporter made."""
    done = subprocess.run(  # noqa: S603 -- this interpreter and the program above.
        [sys.executable, "-c", start + program, str(root)],
        stdout=subprocess.PIPE,
        text=True,
        check=True,
        timeout=60,
    )
    return done.stdout.strip()


def test_no_thread_starts_before_an_establish(root: Path) -> None:
    """Importing the package and declaring tables leave the process as it was."""
    count = "print(threading.active_count(), len(os.listdir('/proc/self/task')))"
    if not Path("/proc/self/task").exists():
        count = "print(threading.active_count(), 1)"
    assert run_program(count, root) == "1 1"


def test_a_block_that_is_never_left_still_stores_its_rows(root: Path) -> None:
    """A host that ends without leaving the block ends its run at the interpreter's exit."""
    program = """
block = confluence.establish(reporter)
print(block.__enter__().id)
confluence.get_client().write(events, {"name": "n", "size": 1})
"""
    run_id = run_program(program, root)
    assert [file.name for file in root.glob("*.duckdb*")] == [f"{run_id}.00000001.duckdb"]


def test_the_interpreter_ends_after_a_store_that_its_run_gave_up(root: Path) -> None:
    """Decision 0014: a store that is given up at the limit is waited for when the process exits.

    Otherwise the exit takes DuckDB's memory away under it, which can abort the process. The
    run's hold on the lock ends with its last store. What is registered first runs last.
    """
    program = """
@atexit.register
def look():
    with open(os.path.join(sys.argv[1], "writer.lock")) as lock:
        fcntl.flock(lock, fcntl.LOCK_EX | fcntl.LOCK_NB)
    print("free")

confluence = Confluence(Config(shutdown_timeout=timedelta(milliseconds=5)))
events = confluence.time_series(Event, namespace="app", name="plain", tenant=None)
with confluence.establish(reporter), confluence.get_client() as client:
    while confluence.diagnostics().run.role != "writer":
        time.sleep(0.001)
    for size in range(9000):
        client.write(events, {"name": "n", "size": size})
"""
    assert run_program(program, root, "import atexit, fcntl, time\n" + IMPORT) == "free"


def test_a_forked_child_leaves_its_parents_run_alone(root: Path) -> None:
    """Decision 0013, "What happens when the host forks": the child's copy has no run.

    The child leaves the block too, which ends nothing.
    """
    program = """
with confluence.establish(reporter):
    child = os.fork()
    if child:
        status = os.waitpid(child, 0)[1]
    else:
        signal.alarm(30)
    with confluence.get_client() as client:
        client.write(events, {"name": "n", "size": 1})
if not child:
    os._exit(0 if confluence.diagnostics().discarded_not_established == 1 else 1)
print(status, confluence.diagnostics().run.tables["app", "plain"].stored)
"""
    assert run_program(program, root) == "0 1"


def test_a_forked_child_ends_at_once(root: Path) -> None:
    """The exit waits for the disk of the process's own runs, and a forked child has none."""
    program = """
with confluence.establish(reporter):
    child = os.fork()
    if not child:
        signal.alarm(30)
        sys.exit(0)
    began = time.monotonic()
    status = os.waitpid(child, 0)[1]
    print(status, time.monotonic() - began < 3)
"""
    assert run_program(program, root, "import time\n" + IMPORT + DECLARE) == "0 True"


def test_a_child_forked_among_writes_closes_the_handle_they_go_through(root: Path) -> None:
    """Decision 0013, "What happens when the host forks": no lock of a parent's thread holds it."""
    program = """
client = confluence.get_client()
stop = threading.Event()

def write():
    while not stop.is_set():
        client.write(events, {"name": "n", "size": 1})

with confluence.establish(Fake()):
    writers = [threading.Thread(target=write) for _ in range(3)]
    for writer in writers:
        writer.start()
    stuck = 0
    for _ in range(300):
        child = os.fork()
        if not child:
            signal.alarm(3)
            client.__exit__(None, None, None)
            os._exit(0)
        stuck += os.waitpid(child, 0)[1] != 0
        if stuck:
            break
    stop.set()
    for writer in writers:
        writer.join()
print(stuck)
"""
    assert run_program(program, root) == "0"


def test_a_child_forked_before_the_first_confluence_may_establish(root: Path) -> None:
    """Decision 0013: a forked child is one of a process in which a confluence existed.

    Importing the package makes none, so this child is a process like any other.
    """
    program = """
child = os.fork()
if child:
    print(os.waitpid(child, 0)[1])
else:
    signal.alarm(60)
    confluence = Confluence(patient)
    events = confluence.time_series(Event, namespace="app", name="plain", tenant=None)
    with confluence.establish(reporter), confluence.get_client() as client:
        client.write(events, {"name": "n", "size": 1})
    os._exit(0 if confluence.diagnostics().run.stored_position == 1 else 1)
"""
    assert run_program(program, root, start=IMPORT) == "0"
    assert len(list(root.glob("*.duckdb"))) == 1


@pytest.mark.parametrize("parent", ["Fake()", "reporter"])
def test_a_fork_while_the_parent_logs_leaves_the_child_free(root: Path, parent: str) -> None:
    """The child of a run whose host's handler is blocked at the fork, with its lock held.

    The copy of the confluence has no run. A confluence of the child's own is refused a
    production run, but its fake run works, and its records are logged.
    """
    program = """
parent = os.getpid()
entered, release, logged = threading.Event(), threading.Event(), []

class Handler(logging.Handler):
    def emit(self, record):
        if os.getpid() == parent:
            entered.set()
            release.wait()
        else:
            logged.append(record.transect_phase)

logging.getLogger("transectpy").addHandler(Handler())

def lose(confluence, table):
    with confluence.get_client() as client:
        client.write(table, {"name": "n"})

def check():
    assert confluence.diagnostics().run is None
    lose(confluence, events)
    assert confluence.diagnostics().discarded_not_established == 1
    own = Confluence()
    table = own.time_series(Event, namespace="app", name="plain", tenant=None)
    try:
        with own.establish(reporter):
            raise AssertionError
    except EstablishError:
        pass
    with own.establish(Fake()) as run:
        lose(own, table)
    assert [write.outcome for write in run.recorded_writes] == ["rejected_invalid"]
    assert logged == ["onset", "total"]

with confluence.establish(PARENT):
    writer = threading.Thread(target=lose, args=(confluence, events))
    writer.start()
    entered.wait()
    child = os.fork()
    if not child:
        signal.alarm(30)
        try:
            check()
        except BaseException:
            sys.excepthook(*sys.exc_info())
            os._exit(1)
        os._exit(0)
    status = os.waitpid(child, 0)[1]
    release.set()
    writer.join()
print(status, confluence.diagnostics().run.tables["app", "plain"].rejected_invalid)
"""
    assert run_program(program.replace("PARENT", parent), root) == "0 1"
