# Copyright 2026 Steven Cutting
"""Exercise the installed wheel in isolation, offline."""

import importlib.metadata
from typing import TypedDict

import transectpy


class Heartbeat(TypedDict):
    """One observation of the host's progress."""

    sequence: int
    payload: transectpy.Json


assert transectpy.__version__ == importlib.metadata.version("transectpy")
confluence = transectpy.Confluence()
heartbeats = confluence.time_series(Heartbeat, namespace="smoke", name="heartbeats", tenant=None)
reporter = transectpy.Fake()
with confluence.establish(reporter), confluence.get_client() as client:
    client.write(heartbeats, Heartbeat(sequence=1, payload={"ready": [True, None]}))
assert reporter.records[0]["outcome"] == "accepted"
assert reporter.records[0]["values"] == {"sequence": 1, "payload": {"ready": [True, None]}}
print(f"transectpy {transectpy.__version__} recorded a row from {transectpy.__file__}")
