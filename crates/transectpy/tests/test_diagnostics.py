# Copyright 2026 Steven Cutting
"""Surface Diagnostics: the confluence-wide part of the snapshot."""

import transectpy
from support import Event
from transectpy import Confluence, Fake, Table


def test_a_new_confluence_reports_zeros_and_no_run(confluence: Confluence) -> None:
    """Diagnostics is there from the first moment."""
    snapshot = confluence.diagnostics()
    assert (
        snapshot.discarded_not_established,
        snapshot.discarded_closing,
        snapshot.discarded_client_closed,
        snapshot.discarded_foreign_table,
    ) == (0, 0, 0, 0)
    assert snapshot.run is None


def test_the_four_discards_count_since_the_confluence_was_made(
    confluence: Confluence, plain: Table[Event, None]
) -> None:
    """They are not a run's: an establish does not set them back to zero."""
    with confluence.get_client() as client:
        client.write(plain, {"name": "n", "size": 1})
    with confluence.establish(Fake()):
        pass
    with confluence.establish(Fake()):
        assert confluence.diagnostics().discarded_not_established == 1


def test_a_snapshot_does_not_change_after_it_is_taken(
    confluence: Confluence, plain: Table[Event, None]
) -> None:
    """A snapshot is a copy."""
    before = confluence.diagnostics()
    with confluence.get_client() as client:
        client.write(plain, {"name": "n", "size": 1})
    assert before.discarded_not_established == 0
    assert confluence.diagnostics().discarded_not_established == 1


def test_what_the_client_tells_can_be_put_in_a_set(
    confluence: Confluence, plain: Table[Event, None]
) -> None:
    """Each object equals only itself, as the stub's plain classes say."""
    with confluence.establish(Fake()) as run, confluence.get_client() as client:
        client.write(plain, {"name": "n", "size": 1})
    first, second = confluence.diagnostics(), confluence.diagnostics()
    told = {first, second, first.run, second.run, *run.recorded_writes}
    assert len(told) == len([first, second, first.run, second.run, *run.recorded_writes])


def test_there_is_no_other_channel() -> None:
    """TwoChannels: the snapshot and the host's logs, and nothing else."""
    assert not any(
        "metric" in name.lower() or "prometheus" in name.lower() for name in transectpy.__all__
    )
