# PROTOTYPE, KEPT FOR THE RECORD: see README.md for its purpose, scope and
# where its claims end. Not runnable, and not collected by the repository's
# pytest. It proposes and adopts nothing; see transectpy_sketch.py for
# the contract and the strawman and divergence indexes.
"""Scene 3: the application's own tests, against the fake reporter: the same
establish the application uses, given a Fake() (DIVERGES D1)."""

from __future__ import annotations

import pytest

from transectpy_sketch import Attribution, Fake, WriteOutcome

# The application's telemetry module from scene 1.
from scene_web_service import BuildInfo, RequestLog, confluence


@pytest.fixture
def fake():
    # No location, no data writer, no queue bound. Nested inside another
    # establish this would raise AlreadyEstablished. The records live on the
    # Fake, not the run (DIVERGES D4), and stay readable after the block.
    fake = Fake()
    with confluence.establish(fake):
        yield fake


def handle_request(tenant: str | None) -> None:
    """Stand-in for the application code under test."""
    with confluence.get_client(tenant=tenant) as client:
        client.write(RequestLog(route="/orders", status=201, duration_ms=12.5))
        client.write(BuildInfo(version="1.4.2", git_sha="abc123"))


def test_request_is_logged_for_its_tenant(fake):
    handle_request(tenant="acme")

    [log, build] = fake.writes
    assert log.table is RequestLog.__transect_table__
    assert log.outcome is WriteOutcome.ACCEPTED
    assert log.attribution is Attribution.ATTRIBUTED
    assert log.tenant == "acme"
    assert log.row == RequestLog(route="/orders", status=201, duration_ms=12.5)

    # The handle's tenant is not applied to a tenant-free table.
    assert build.attribution is Attribution.UNTENANTED
    assert build.tenant is None


def test_no_write_drops_a_tenant(fake):
    handle_request(tenant="acme")
    handle_request(tenant=None)

    assert not any(w.tenant_dropped for w in fake.writes)


def test_unauthenticated_request_is_unattributed(fake):
    handle_request(tenant=None)

    assert fake.writes[0].attribution is Attribution.UNATTRIBUTED


def test_wrong_type_is_rejected_invalid(fake):
    with confluence.get_client(tenant="acme") as client:
        # status is declared int. No conversion, and write does not raise.
        client.write(RequestLog(route="/orders", status="201", duration_ms=12.5))
        # An int in a float column is also refused (STRAWMAN Q20).
        client.write(RequestLog(route="/orders", status=201, duration_ms=12))

    for w in fake.writes:
        assert w.outcome is WriteOutcome.REJECTED_INVALID
        # Not accepted, so nothing was resolved.
        assert w.attribution is None
        assert w.tenant is None
        assert w.tenant_dropped is False


def test_missing_field_raises_before_write(fake):
    # THE COST OF TYPED CLASSES (DIVERGES D7, left open). The dataclass
    # constructor raises in application code, before write is ever called. So
    # a missing or unknown field is a TypeError, not rejected_invalid, and
    # nothing is recorded. A type checker reports both lines before they run.
    with confluence.get_client(tenant="acme") as client:
        with pytest.raises(TypeError):
            client.write(RequestLog(route="/orders", status=201))  # no duration_ms
        with pytest.raises(TypeError):
            RequestLog(route="/orders", status=201, duration_ms=1.0, colour="red")

    assert fake.writes == []


def test_write_after_handle_closed_is_recorded(fake):
    with confluence.get_client(tenant="acme") as client:
        pass
    client.write(RequestLog(route="/late", status=200, duration_ms=1.0))

    [late] = fake.writes
    assert late.outcome is WriteOutcome.DISCARDED_CLIENT_CLOSED
    assert confluence.diagnostics().discarded_client_closed >= 1


def test_a_fake_keeps_its_latest_run():
    # Not the fixture: nested inside its establish, the second establish
    # would raise AlreadyEstablished. Two runs in sequence instead, with one
    # Fake. DIVERGES (D4): each start clears the records, so only the latest
    # run's are kept, as diagnostics keep only the latest run (Q29).
    fake = Fake()
    with confluence.establish(fake):
        handle_request(tenant="acme")
    assert len(fake.writes) == 2

    with confluence.establish(fake):
        handle_request(tenant="globex")

    [log, _build] = fake.writes
    assert log.tenant == "globex"
