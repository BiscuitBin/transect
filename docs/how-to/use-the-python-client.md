---
title: "Use the Python client"
kind: "how-to"
audience: ["user", "operator"]
canonical_for: ["python_client_usage"]
requires: []
---

# Use the Python client

Declare tables once in a module that your application imports. At startup, establish a
reporter on that module's confluence. One run can be active on a confluence at a
time. The same code can then write rows to a fake in a test or to DuckDB files in
production. To try the examples, build the package in the project's Python environment
with `just py-develop` after
[setting up the checkout](develop-locally.md).

## Declare tables

This `telemetry.py` module records one row per HTTP request and keeps the latest status
of each job. A component identifies the library responsible for a declaration. The
run's producer identifies the process writing the rows.

```python
from typing import NotRequired, TypedDict

from transectpy import Component, Config, Confluence


class Scope(TypedDict):
    org: str
    env: str


class Request(TypedDict):
    path: str
    status: int
    ms: NotRequired[float]


class JobKey(TypedDict):
    job: int


class JobState(TypedDict):
    status: str


confluence = Confluence(Config(shutdown_timeout=20))
requests = confluence.time_series(
    Request,
    namespace="ops",
    name="request_log",
    tenant=Scope,
    component=Component("http_client", version="2.3.1"),
)
jobs = confluence.keyed_state(
    JobKey,
    JobState,
    namespace="ops",
    name="job_state",
    tenant=None,
)
```

Use `bool`, `int`, `float`, `str`, `bytes`, `datetime.datetime` or `transectpy.Json` for
a column. Use `NotRequired[T]` or a `total=False` dictionary for optional fields.
Only optional fields may use `T | None`. Key fields must be required, with at least one
field and distinct names from the value fields. Keys exclude `float` and `Json`.
Pass `tenant` explicitly on each declaration. A scope lists required string levels in
path order. Use `tenant=None` for a table independent of tenants. An invalid
declaration or a conflicting definition for an existing table raises
`DeclarationError`.

## Write and check a row in a test

Use a handle for one thread or task. A time series write takes one row. A keyed write
takes separate key and value dictionaries. Constructing them with their declared
`TypedDict` names also lets strict mypy check the call.

```python
from transectpy import Fake
from telemetry import JobKey, JobState, Request, confluence, jobs, requests

fake = Fake()
with confluence.establish(fake):
    with confluence.get_client(tenant={"org": "acme", "env": "prod"}) as client:
        client.write(requests, Request(path="/health", status=200))
        client.write(jobs, JobKey(job=7), JobState(status="queued"))
        client.write(requests, Request(path="/retry", status=503), tenant={"org": "acme"})

first, job, retry = fake.records
assert first["outcome"] == "accepted" and first["attribution"] == "attributed"
assert job["key"] == {"job": 7} and job["attribution"] == "untenanted"
assert retry["attribution"] == "unattributed"
```

The last write replaces the handle's whole tenant path. Its missing `env` leaves the
row unattributed. An empty string or `None` also means a missing level. Transect
ignores extra levels on a handle. It drops nonempty extra levels supplied on a write
and increments `tenant_dropped` once for each affected accepted write. Keyed rows with
the same resolved tenant and key replace one another within a file. Across files,
compare positions for that slot within the same run to find the latest value.

`write` returns `None`. A missing required field, a value of the wrong type or an
unknown column rejects the whole row as `rejected_invalid`. Values must match their
declared types. Supply a signed 64-bit integer, a finite float or a timezone-aware
datetime where the declaration calls for one. A write on a closed handle raises
`ClientClosedError`. `Fake()` takes no settings
and exposes the latest fake run's writes, including rejected ones, through
`fake.records`.

## Run a parent and its tasks

Give the parent and its tasks the same writable root and plain HTTP receiver endpoint.
Each process establishes its own run. A task can read the parent's run ID from a
variable set by the host. Its own `run.id` belongs on its log records so a receiver
can match them to the task's rows. Configure the host's logger to keep the
`transect_run_id` field on those records. Save this example beside `telemetry.py` as
`task.py`.

```python
import logging
import os
import sys

from transectpy import Producer, Production
from telemetry import Request, confluence, requests

root, endpoint = sys.argv[1:]
producer = Producer(
    service="billing",
    process="worker",
    parent_run_id=os.environ["TRANSECT_PARENT_RUN_ID"],
)
with confluence.establish(Production(root, endpoint, producer)) as run:
    logging.getLogger("billing").info("Processing invoice", extra={"transect_run_id": run.id})
    with confluence.get_client(tenant={"org": "acme", "env": "prod"}) as client:
        client.write(requests, Request(path="/invoice", status=200, ms=12.5))
```

`Producer` requires a service name. Omit `host` to detect the hostname, supply a
string to override it, or pass `host=None` to store NULL. Omit `pid` to
detect the process ID or pass `pid=None` to store NULL. The process role and parent
run ID are optional. Producer settings stay with the task's file even if another run
delivers it.

Save the following as `parent.py`. Give it the root and endpoint as its two arguments.
The parent waits for its child **inside** its establish block, so the final sweep can
claim the task's closed files.

```python
import os
import subprocess
import sys
from pathlib import Path

from transectpy import Producer, Production
from telemetry import JobKey, JobState, confluence, jobs

root, endpoint = sys.argv[1:]
reporter = Production(root, endpoint, Producer("billing", process="parent"), sweep=True)
with confluence.establish(reporter) as run:
    subprocess.run(
        [sys.executable, str(Path(__file__).with_name("task.py")), root, endpoint],
        env={**os.environ, "TRANSECT_PARENT_RUN_ID": run.id},
        check=True,
    )
    with confluence.get_client() as client:
        client.write(jobs, JobKey(job=7), JobState(status="done"))
```

During a run, the writer closes DuckDB files on age or size. The pusher sends each
closed file and deletes it when the receiver confirms it. A sweeping parent also
looks for unclaimed locations at startup and periodically thereafter. It recovers
files left by a killed task and delivers them under their original run IDs. Forked
workers are unsupported. Start tasks in a fresh interpreter, as in the example.

At block exit, Transect stops taking writes, drains the queue and closes the open
file. `sweep` defaults to `False`, and `final_push=None` follows `sweep`. The parent
above takes one last look for leftovers and pushes within its shutdown budget. The
task leaves any remaining files for a sweeper. Set `final_push=True` or
`False` to choose explicitly. Ordinary push errors are retried. A permanent refusal
discards the file and counts the loss.

Transect installs no signal handler. A host can register a `signal.signal` handler for
`SIGTERM` on its main thread that raises `SystemExit` so Python unwinds the context
managers. Arrange for all tasks to finish before the parent's block exits, including
on this shutdown path. Under Kubernetes, raise `shutdown_timeout` to leave room for
the final sweep and push, while keeping it below the pod's termination grace period
and allowing time for task shutdown. When the budget expires, the block still exits
normally, or propagates the host exception already leaving it. Rows still queued or in
an unfinished batch count as `lost_shutdown`. Closed files can be swept later if the
root survives.

## Read diagnostics and logs

`confluence.diagnostics()` returns a snapshot. Its `discards` count writes over the
confluence's lifetime, including writes outside an established run. Its `run` is
`None` before the first establish and describes the most recent run even after exit.
For example, after the parent's block, inspect the table and delivery separately.

```python
snapshot = confluence.diagnostics()
recent = snapshot["run"]
if recent is not None:
    table = recent["tables"][("ops", "job_state")]
    print(table["accepted"], table["stored"], table["failures"])
    delivery = recent["production"]
    if delivery is not None:
        print(delivery["push_status"], delivery["push_failures"], recent["confirmed_position"])
```

`last_position`, `stored_position` and `confirmed_position` track writes through the
queue, store and receiver. Table failure counts distinguish invalid rows, eviction,
shutdown loss and loss after storage. Production diagnostics also give the writer
status, local database size and losses from swept files. Instants in diagnostics and
timestamp values in fake records are integer UTC microseconds since the Unix epoch.

Route `logging.getLogger("transectpy")` through the host's logging configuration.
Transect installs no handler. A table's first loss of a given kind produces a record
at onset and a total at run end. A dropped tenant level produces a warning. Records
carry an `event` and, where applicable, `namespace`, `table_name`, `kind` and `count`.
At block exit the binding waits for queued records to reach the host logger, up to
the time left in `shutdown_timeout`. A slow handler can finish after the block exits.

## Set limits

Pass overrides as keyword arguments to `Config`. Sizes are integer bytes and row
counts are integers. Durations accept finite integer or float seconds and round to
the nearest nanosecond. All settings must be positive after rounding. Booleans are
invalid. The declarations above override only `shutdown_timeout`.

| Setting | Default | What it limits |
| --- | ---: | --- |
| `queue_capacity` | 10,000 rows | Rows waiting across all tables of one writer |
| `queue_byte_limit` | 64 MiB | Queued value bytes across those tables |
| `max_row_size` | 256 KiB | Value bytes in one row |
| `file_max_age` | 300 s | Age from the first stored row, varied by up to 20% either way per file |
| `file_max_size` | 25 MiB | Database plus write-ahead log, checked after each batch |
| `sweep_interval` | 5 s | Time between scans for leftovers |
| `push_timeout` | 30 s | Budget for one file push attempt |
| `retry_initial_wait` | 1 s | First upper bound for a random wait after a failed push |
| `retry_max_wait` | 60 s | Maximum upper bound as retry waits double |
| `shutdown_timeout` | 2 s | Shared elapsed budget for draining, closing and final delivery |
| `run_disk_limit` | 100 MiB | Disk space used by a live run |
| `root_disk_limit` | 1,000 MiB | Disk space across the shared root |

`queue_byte_limit` must be at least twice `max_row_size`, and `retry_max_wait` must be
at least `retry_initial_wait`. Either queue limit can cause a write to be refused or
an older row to be evicted. Under disk pressure a live run removes its oldest eligible
closed files. A sweeper enforcing the root limit can remove unclaimed leftovers,
oldest run first. A delete already in progress on a stalled disk can carry block
exit past the shutdown budget.
