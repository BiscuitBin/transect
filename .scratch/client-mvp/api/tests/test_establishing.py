"""Surface Establishing: the block that is a run. Slices 1 (fake) and 2 to 4 (production)."""

import multiprocessing
import os
from pathlib import Path

import pytest

from tests.conftest import Event, OrgProject, Receiver
from transectpy import Config, Confluence, EstablishError, Fake, Producer, Production, Scope, Table


def test_establish_yields_the_run_and_its_id(confluence: Confluence) -> None:
    """RunIdReturned: a lower-case UUIDv7, the same id the snapshot shows."""
    with confluence.establish(Fake()) as run:
        assert len(run.id) == 36 and run.id[14] == "7" and run.id == run.id.lower()
        snapshot = confluence.diagnostics().run
        assert snapshot is not None and snapshot.id == run.id


def test_one_establish_after_another_is_a_new_run(confluence: Confluence) -> None:
    with confluence.establish(Fake()) as first:
        pass
    with confluence.establish(Fake()) as second:
        pass
    assert first.id != second.id


def test_a_nested_establish_is_refused_and_the_outer_run_stays(confluence: Confluence, plain: Table[Event, None]) -> None:
    """Establishing.LoudFailure: if the host catches a refusal, the confluence is as it was."""
    with confluence.establish(Fake()) as outer:
        with pytest.raises(EstablishError), confluence.establish(Fake()):
            pass
        with confluence.get_client() as client:
            client.write(plain, {"name": "n", "size": 1})
        assert len(outer.recorded_writes) == 1


@pytest.mark.parametrize("endpoint", ["", "collector:8080", "https://collector", "http://user@collector", "http://collector/?q=1", "http://collector/#f"])
def test_a_bad_endpoint_is_refused(confluence: Confluence, root: Path, endpoint: str) -> None:
    """valid_endpoint: an http URL with no user name, query or fragment."""
    with pytest.raises(EstablishError), confluence.establish(Production(root=root, endpoint=endpoint, producer=Producer("tests"))):
        pass
    assert confluence.diagnostics().run is None


@pytest.mark.parametrize("producer", [Producer(""), Producer("svc", host=""), Producer("svc", process="a\x00b"), Producer("svc", parent_run_id="NOT-A-RUN-ID")])
def test_a_malformed_producer_setting_is_refused(confluence: Confluence, root: Path, producer: Producer) -> None:
    """ProducerSettings.is_valid (ticket 43, "Bad optional")."""
    with pytest.raises(EstablishError), confluence.establish(Production(root=root, endpoint="http://127.0.0.1:1", producer=producer)):
        pass


def test_establish_does_not_contact_the_receiver(confluence: Confluence, root: Path) -> None:
    """A receiver that is down does not fail establish: rows are stored and pushes retried."""
    with confluence.establish(Production(root=root, endpoint="http://127.0.0.1:1", producer=Producer("tests"))) as run:
        assert (root / run.id).is_dir()


def test_each_run_gets_its_own_folder_under_the_root(confluence: Confluence, root: Path) -> None:
    """CreateRunLocation; ClaimOwnLocation; OneHolderPerLocation."""
    other = Confluence()
    production = Production(root=root, endpoint="http://127.0.0.1:1", producer=Producer("tests"))
    with confluence.establish(production) as first, other.establish(production) as second:
        assert {p.name for p in root.iterdir()} == {first.id, second.id}


def test_the_end_of_establish_is_bounded(root: Path, small: Config) -> None:
    """BoundedEndOfEstablish: a final push that cannot succeed is given up at shutdown_timeout, 1 second here."""
    import time

    confluence = Confluence(small)
    plain = confluence.time_series(Event, namespace="app", name="plain", tenant=None)
    with confluence.establish(Production(root=root, endpoint="http://127.0.0.1:1", producer=Producer("tests"), final_push=True)):
        with confluence.get_client() as client:
            client.write(plain, {"name": "n", "size": 1})
        start = time.monotonic()
    assert 0.5 < time.monotonic() - start < 2.5


def _establish_in_child(root: str, results: "multiprocessing.Queue[str]", inherited: Confluence) -> None:
    production = Production(root=root, endpoint="http://127.0.0.1:1", producer=Producer("tests"))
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
    """Decision 0013, "What happens when the host forks": a production establish in a forked
    child fails loudly, whatever root it names; a fake is refused on the inherited copy and
    allowed on a confluence the child makes for itself."""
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


def test_a_forked_childs_copy_discards_writes(confluence: Confluence, events: Table[Event, OrgProject], org_project: Scope[OrgProject]) -> None:
    """ForkCopiesConfluence; InheritedConfluenceCarriesState: the copy has no run, so a write
    through it is discarded and counted."""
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
    import subprocess
    import sys

    program = (
        "from transectpy import Confluence, Producer, Production\n"
        f"with Confluence().establish(Production(root={str(root)!r}, endpoint={receiver.endpoint!r}, producer=Producer('tests'))) as run:\n"
        "    print(run.id)\n"
    )
    done = subprocess.run([sys.executable, "-c", program], capture_output=True, text=True, check=True)
    assert len(done.stdout.strip()) == 36
