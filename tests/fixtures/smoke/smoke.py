# Copyright 2026 Steven Cutting
"""Import the installed wheel in isolation, check its version, and write a row with it."""

import importlib.metadata
import tempfile
from datetime import timedelta
from pathlib import Path
from typing import TypedDict

import transectpy

assert transectpy.__version__ == importlib.metadata.version("transectpy")


class Event(TypedDict):
    """A row with a column whose annotation is the package's own."""

    name: str
    detail: transectpy.Json


# A busy machine may need more than the default two seconds to store the row.
limits = transectpy.Config(shutdown_timeout=timedelta(seconds=30))
confluence = transectpy.Confluence(limits)
events = confluence.time_series(Event, namespace="app", name="events", tenant=None)

with confluence.establish(transectpy.Fake()) as fake, confluence.get_client() as client:
    client.write(events, {"name": "n", "detail": {"nested": [1, None]}})
assert [write.outcome for write in fake.recorded_writes] == ["accepted"]

with tempfile.TemporaryDirectory() as root:
    reporter = transectpy.Production(
        root=root,
        endpoint="http://127.0.0.1:1",
        producer=transectpy.Producer("smoke"),
        final_push=False,
    )
    with confluence.establish(reporter) as run, confluence.get_client() as client:
        client.write(events, {"name": "n", "detail": "text"})
    assert [file.name for file in Path(root).glob("*.duckdb*")] == [f"{run.id}.00000001.duckdb"]
latest = confluence.diagnostics().run
assert latest is not None
assert latest.tables["app", "events"].stored == 1

print(f"transectpy {transectpy.__version__} imported from {transectpy.__file__}")
