"""Surface HostLog: what the client writes to the host's logs. Slices 5, 6 and 8."""

import logging
from pathlib import Path

import pytest

from tests.conftest import Event, Receiver, transect_records
from transectpy import LOGGER_NAME, Config, Confluence, Fake, Producer, Production, Table


def test_the_logger_has_no_handler_not_even_a_null_one() -> None:
    """StandardFacade (ticket 38, "NullHandler")."""
    assert LOGGER_NAME == "transectpy"
    assert logging.getLogger(LOGGER_NAME).handlers == []


def test_the_first_loss_of_a_kind_is_logged_at_once_and_its_total_at_the_end(confluence: Confluence, plain: Table[Event, None], caplog: pytest.LogCaptureFixture) -> None:
    """OpenFailureEpisode, LogOnset, CountIntoEpisode, ReportEpisodesAtEnd, LogTotal; OnsetThenTotal."""
    with confluence.establish(Fake()) as run, confluence.get_client() as client:
        for _ in range(3):
            client.write(plain, {"name": "n"})  # type: ignore[call-overload]  # pyright: ignore[reportArgumentType, reportCallIssue]  # ty: ignore[missing-typed-dict-key, no-matching-overload]
        (onset,) = transect_records(caplog)
        assert onset["levelno"] == logging.WARNING
        assert {k: v for k, v in onset.items() if k.startswith("transect_")} == {
            "transect_event": "table_failure",
            "transect_run_id": run.id,
            "transect_namespace": "app",
            "transect_table": "plain",
            "transect_kind": "invalid",
            "transect_phase": "onset",
            "transect_count": 1,
        }
    _, total = transect_records(caplog)
    assert (total["transect_phase"], total["transect_count"]) == ("total", 3)


def test_each_kind_and_table_has_its_own_pair(confluence: Confluence, plain: Table[Event, None], caplog: pytest.LogCaptureFixture) -> None:
    other = confluence.time_series(Event, namespace="app", name="other", tenant=None)
    row: Event = {"name": "n", "size": 1}
    with confluence.establish(Fake()), confluence.get_client() as client:
        client.write(plain, {"name": "n"})  # type: ignore[call-overload]  # pyright: ignore[reportArgumentType, reportCallIssue]  # ty: ignore[missing-typed-dict-key, no-matching-overload]
        client.write(other, {"name": "n"})  # type: ignore[call-overload]  # pyright: ignore[reportArgumentType, reportCallIssue]  # ty: ignore[missing-typed-dict-key, no-matching-overload]
        client.write(plain, row, tenant={"org": "o"})  # type: ignore[arg-type]  # pyright: ignore[reportCallIssue]  # ty: ignore[no-matching-overload]
    seen = sorted((str(r["transect_table"]), str(r["transect_kind"]), str(r["transect_phase"])) for r in transect_records(caplog))
    assert seen == [
        ("other", "invalid", "onset"), ("other", "invalid", "total"),
        ("plain", "invalid", "onset"), ("plain", "invalid", "total"),
        ("plain", "tenant_dropped", "onset"), ("plain", "tenant_dropped", "total"),
    ]


def test_unattributed_rows_and_the_four_discards_are_counted_and_not_logged(confluence: Confluence, plain: Table[Event, None], caplog: pytest.LogCaptureFixture) -> None:
    """Open question 22, accepted for the MVP."""
    with confluence.get_client() as client:
        client.write(plain, {"name": "n", "size": 1})
    assert transect_records(caplog) == []


def test_failed_pushes_get_one_record_at_the_first_and_one_total(root: Path, small: Config, caplog: pytest.LogCaptureFixture) -> None:
    """FailPush, ReportFailedPushesAtEnd. Small retry waits: the final push never succeeds, and the wait it leaves belongs to the process."""
    confluence = Confluence(small)
    plain = confluence.time_series(Event, namespace="app", name="plain", tenant=None)
    with confluence.establish(Production(root=root, endpoint="http://127.0.0.1:1", producer=Producer("tests"), final_push=True)):
        with confluence.get_client() as client:
            client.write(plain, {"name": "n", "size": 1})
    pushes = [r for r in transect_records(caplog) if r["transect_event"] == "failed_push"]
    assert [r["transect_phase"] for r in pushes] == ["onset", "total"]
    assert pushes[0]["transect_count"] == 1


def test_a_refused_file_is_logged_when_the_refusal_arrives(confluence: Confluence, plain: Table[Event, None], root: Path, receiver: Receiver, caplog: pytest.LogCaptureFixture) -> None:
    """RefuseFile: the record gives the run, the file number and the reason, cut at 200 characters,
    and no number of rows. The rows are counted and logged as lost when the file is deleted."""
    receiver.refuse_next("x" * 300)
    with confluence.establish(Production(root=root, endpoint=receiver.endpoint, producer=Producer("tests"), final_push=True)) as run:
        with confluence.get_client() as client:
            client.write(plain, {"name": "n", "size": 1})
    (refused,) = [r for r in transect_records(caplog) if r["transect_event"] == "refused_file"]
    assert (refused["transect_source_run_id"], refused["transect_file_number"], refused["transect_reason"]) == (run.id, 1, "x" * 200)
    assert "transect_rows_lost" not in refused
    kinds = [(r["transect_kind"], r["transect_phase"]) for r in transect_records(caplog) if r["transect_event"] == "table_failure"]
    assert kinds == [("after_store", "onset"), ("after_store", "total")]


def test_a_burst_logs_its_losses_once_each(root: Path, small: Config, caplog: pytest.LogCaptureFixture) -> None:
    """A task that writes at full speed: thousands of losses, a handful of records."""
    confluence = Confluence(small)
    plain = confluence.time_series(Event, namespace="app", name="plain", tenant=None)
    with confluence.establish(Production(root=root, endpoint="http://127.0.0.1:1", producer=Producer("tests"))):
        with confluence.get_client() as client:
            for size in range(100_000):
                client.write(plain, {"name": "n", "size": size})
    table_records = [r for r in transect_records(caplog) if r["transect_event"] == "table_failure"]
    assert len(table_records) <= 2 * 4
