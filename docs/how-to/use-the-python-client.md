---
title: "Use the Python client"
kind: "how-to"
audience: ["user", "operator", "contributor", "agent"]
canonical_for: ["python_client_usage"]
requires: []
---

# Use the Python client

Declare tables when your application is imported, establish a run for the life of the process,
and write rows from anywhere in between. This page shows each step, then how to run several
processes on one root folder. [How the client works](../explanation/how-the-client-works.md)
says what happens behind it.

The package needs CPython 3.11 or newer on Linux or macOS. So far it was built and tested on x86_64
Linux only. It is not published yet. From a
checkout, `just wheel` builds it into `dist/`, and `just py-develop` builds it in place into
the checkout's own environment ([Develop locally](develop-locally.md)).

The examples are files of one small application. Save each under the name in its first line, all
in one folder.

## Declare tables

A table's columns are the fields of a `TypedDict`:

```python
# telemetry.py
from typing import NotRequired, TypedDict

from transectpy import Confluence, Json


class OrgProject(TypedDict):
    org: str
    project: str


class Request(TypedDict):
    path: str
    status: int
    seconds: NotRequired[float]
    detail: NotRequired[Json]


class WorkerKey(TypedDict):
    pid: int


class WorkerState(TypedDict):
    last_path: str


confluence = Confluence()
org_project = confluence.scope(OrgProject)
requests = confluence.time_series(Request, namespace="web", name="requests", tenant=OrgProject)
workers = confluence.keyed_state(
    WorkerKey, WorkerState, namespace="web", name="workers", tenant=None
)
```

- A **time series** table gets a row for each write. A **keyed state** table keeps the latest
  value for each key in a file, whichever process wrote it.
- A column is `bool`, `int`, `float`, `str`, `bytes`, `datetime` or `transectpy.Json`. A key
  cannot be a `float` or `Json`. Mark an optional column with `NotRequired`.
- `tenant` names the levels that say whose row it is, or is `None`. It has no default.
- A **scope** names the levels that a handle is opened with. `get_client(org_project, {...})` binds
  them to every write through the handle. `get_client()` opens a handle without a tenant.
- A library that declares its own tables passes `component=Component("name", version="1.2")`.

Making a confluence or a table starts no thread and opens no file. A bad declaration raises
`DeclarationError` at once. So does a second declaration of a name that differs from the first.

## Write rows

Open a handle for each unit of work, such as a request, and write through it:

```python
# handler.py
import os

from telemetry import confluence, org_project, requests, workers


def handle(path: str) -> None:
    with confluence.get_client(org_project, {"org": "acme", "project": "shop"}) as client:
        client.write(requests, {"path": path, "status": 200, "detail": {"cached": True}})
        client.write(workers, {"pid": os.getpid()}, {"last_path": path})
```

A type checker holds each `dict` to its table's `TypedDict`. Use a handle only in the thread or
task that opened it.

A write returns nothing and never waits for a row to be stored or pushed. A row that cannot be
taken is counted, and not raised:

- A value that does not fit its column drops the whole row. Nothing is converted: an `int` is no
  `float`, and a `datetime` needs a time zone.
- When a level of the tenant is missing, empty or `None`, the row is kept and marked
  `unattributed`, with no levels.
- `tenant={...}` on a write replaces the handle's whole tenant for that write.
- Outside a run, writes are discarded. So library code can always write.

Only a write through a handle whose block has ended raises: `ClientClosedError`, after the write
is counted.

## Test your own code

`Fake()` checks each write as a production run does and keeps what became of it. It starts no
thread and stores nothing:

```python
# test_handler.py
import os

from handler import handle
from telemetry import confluence
from transectpy import Fake


def test_a_request_is_recorded() -> None:
    with confluence.establish(Fake()) as run:
        handle("/")
    request, worker = run.recorded_writes
    assert (request.name, request.outcome) == ("requests", "accepted")
    assert request.values == {"path": "/", "status": 200, "detail": {"cached": True}}
    assert request.tenant == {"org": "acme", "project": "shop"}
    assert worker.values == {"pid": os.getpid(), "last_path": "/"}
    assert worker.attribution == "untenanted"
```

A fake run has no queue limit, so it never refuses a row for want of room. `recorded_writes` can
still be read after the block.

## Establish a production run

Make the run the top-level block of the process. A run needs a root folder on a local disk, the
address of a receiver, and the name of the service:

```python
# serve.py
import signal
import sys
import time

from handler import handle
from telemetry import confluence
from transectpy import Producer, Production

# On SIGTERM leave the block as on any other exit, so that its rows are stored.
signal.signal(signal.SIGTERM, lambda _signal, _frame: sys.exit(0))

root, endpoint = sys.argv[1:]
reporter = Production(root=root, endpoint=endpoint, producer=Producer("shop"))
with confluence.establish(reporter) as run:
    print("run", run.id, flush=True)
    while True:
        handle("/")
        time.sleep(0.1)
```

```sh
python serve.py /var/lib/shop/transect http://127.0.0.1:8080
```

- **Establish** makes the folder if it is missing. It raises `EstablishError` if the folder cannot
  be used, if its path is too long for a socket in it, or if a setting is malformed. It does not
  contact the receiver. If that is down, rows are stored and the push is tried again.
- **The folder** gets the permissions that your process gives by default, and so do its files. Whoever
  can read it can read the rows, and can hold its lock, so that no run stores anything. Make it
  yourself, open only to the processes that share it, if the machine has other users.
- **`run.id`** is in every row of the run. Add it to your own log events to join the two.
- **The end of the block** stores what is queued and pushes the files. It takes at most
  `shutdown_timeout`, 2 seconds by default. With a receiver that is down it takes all of that.
  Files that are left stay in the folder, for the next run there.
- **The exit of Python** can wait up to five seconds more, for a write to the disk that was still
  running at that limit.
- **Signals.** Transect installs no handler. Without one of yours, Python dies of `SIGTERM` and the
  rows in memory are lost. Under Kubernetes, keep `shutdown_timeout` and those five
  seconds well below the pod's grace period.

`Producer` also takes `process`, the role of this process, and `parent_run_id`. The host name and
the process id are detected. `host=None` and `include_pid=False` leave them out. With
`Production(..., final_push=False)` the end of the block does not wait for pushes.

## Run several processes

Give every process the same root folder and the same endpoint. One run on a root is the
**writer**: it stores the rows of all of them and pushes the files. The others are **senders**: they
send it their rows and store nothing themselves. Nothing is configured. The first run to lock the
folder is the writer.

So **establish the process that lives longest first**, and start the others inside its block:

```python
# parent.py
import subprocess
import sys

from handler import handle
from report import report
from telemetry import confluence
from transectpy import Producer, Production

root, endpoint = sys.argv[1:]
producer = Producer("shop", process="parent")
with confluence.establish(Production(root=root, endpoint=endpoint, producer=producer)) as run:
    task = [sys.executable, "task.py", root, endpoint, run.id]
    tasks = [subprocess.Popen(task) for _ in range(2)]
    handle("/")
    for each in tasks:
        each.wait()
sys.stdout.write(report() + "\n")  # In one piece: the processes share this output.
```

```python
# task.py
import sys

from handler import handle
from report import report
from telemetry import confluence
from transectpy import Producer, Production

root, endpoint, parent = sys.argv[1:]
producer = Producer("shop", process="task", parent_run_id=parent)
with confluence.establish(Production(root=root, endpoint=endpoint, producer=producer)):
    handle("/task")
sys.stdout.write(report() + "\n")  # In one piece: the processes share this output.
```

Both use the `report.py` of the next section. With a receiver at that address,
`python parent.py <root> <endpoint>` prints this, the tasks in either order:

```text
sender: web.requests accepted=1 stored=1 purged=0
sender: web.workers accepted=1 stored=1 purged=0
sender: web.requests accepted=1 stored=1 purged=0
sender: web.workers accepted=1 stored=1 purged=0
writer: web.requests accepted=1 stored=1 purged=1
writer: web.workers accepted=1 stored=1 purged=1
```

The receiver gets one file, with the rows of all three runs. A task's `purged` stays at 0 because
the parent pushed the file after the task had ended.

**What `role` shows.** `confluence.diagnostics().run.role` is `writer`, `sender`, or `electing`
while a run finds out which it is. It is `None` in a fake run.

**When the writer ends,** another run on the root takes its place and pushes what it left.

- An ordinary end of the block loses no row of the others, if the writer can store all that they had
  sent within its `shutdown_timeout`. What it cannot store by then their runs count as
  `lost_store_failed`. A longer `shutdown_timeout` gives it more time.
- A process whose own block ends before it has found a new writer counts the rows that still wait in
  it as `lost_shutdown`. That can happen when busy processes all end at about the same time.
- Until the old writer lets the folder go, the rows of the others wait, each in its own process. If a
  queue fills up in that time, it refuses new rows and counts them. With much to store, or with a
  receiver that is down, that can last the writer's whole `shutdown_timeout`.
- If the writer is killed, each sender counts the rows it had sent and that were not acknowledged as
  `lost_store_failed`. Rows are never sent twice. The writer's own rows in memory are lost and nobody
  counts them. Its files are recovered and pushed by the next writer.
- A new writer first recovers the files it finds. That took about 21 ms for each in our
  measurements, so with hundreds of them the queues can fill before the first row is stored.

**Keep these the same in every process on a root:**

- the version of the client, because a writer refuses a sender with another protocol version;
- the endpoint, because all rows go to the writer's;
- the limits in `Config`, because the writer applies its own. A row larger than the writer's
  `max_row_size` ends the sender's connection, and costs the rows on their way with it;
- each table's definition. While a writer lives it stores a table only as it met it first. Rows with
  another definition are counted as `lost_store_failed`.

## Start processes, do not fork them

Start a process that writes rows with `subprocess`, as above, or with the `spawn` start method of
`multiprocessing`. Establish the run in the process itself.

In a child that is forked and goes on without a new program, a production run is refused with
`EstablishError`, and writes through the parent's tables are discarded and counted. This holds for
`os.fork`, and for the `fork` start method. It also holds for `forkserver`, the default on Linux since
Python 3.14, when the main module makes or imports the confluence: the fork server imports that
module, and then forks.

A child forked from the writer also keeps the root folder locked for as long as it lives. After the
writer ends, no other run can take its place until that child has ended too.

## Read the diagnostics

`confluence.diagnostics()` is a snapshot of every counter. It can be read at any time, after the
block too:

```python
# report.py
from telemetry import confluence


def report() -> str:
    run = confluence.diagnostics().run
    if run is None:
        return "no run yet"
    lines: list[str] = []
    for (namespace, name), table in sorted(run.tables.items()):
        line = f"{run.role}: {namespace}.{name} accepted={table.accepted}"
        line += f" stored={table.stored} purged={table.purged}"
        losses = {
            "rejected_invalid": table.rejected_invalid,
            "rejected_oversize": table.rejected_oversize,
            "rejected_queue_full": table.rejected_queue_full,
            "discarded_writer_stopped": table.discarded_writer_stopped,
            "lost_store_failed": table.lost_store_failed,
            "lost_shutdown": table.lost_shutdown,
            "lost_after_store": table.lost_after_store,
        }
        line += "".join(f" {kind}={count}" for kind, count in losses.items() if count)
        lines.append(line)
    return "\n".join(lines)
```

| Counter of a table | Counts the rows that |
| --- | --- |
| `accepted` | got a place in the queue. |
| `stored` | are in a database file, or were. |
| `purged` | a receiver confirmed, and whose local file is deleted. This is the good ending. A keyed row that a later one in its file replaced is stored and never purged. |
| `rejected_invalid`, `rejected_oversize`, `rejected_queue_full` | did not fit the table, were larger than `max_row_size`, or found the queue full. |
| `discarded_writer_stopped` | came after the run's own thread had died. |
| `lost_store_failed` | could not be stored, or were on their way when a sender lost its writer. |
| `lost_shutdown` | were still waiting when the end of the block reached its limit. |
| `lost_after_store` | were in a file that the receiver refused, that was damaged, or that a disk limit removed. |

A count of lost rows can be too high and never too low, with two exceptions: what a killed process
held in memory, and what a writer tells a sender in the instant in which the sender's run ends. A row
that was stored just before its writer died still arrives. A run that lost its connection and came
back to the same writer can count one row twice: as `lost_store_failed`, and then as `purged` or
`lost_after_store` with its file.

The run also has:

- `queued_now` and `queued_bytes`, which say how full its queue is. The writer's holds the rows of
  senders too, which do not show in the `queued_now` of its tables;
- `last_position`, `stored_position` and `confirmed_position`, which say how far its rows have got;
- `data_writer_status` and, in the writer, `push_status`, each `failing` while the last attempt failed;
- `swept_rows_lost`, in the writer only: lost rows of other runs, which no counter of those runs
  shows. They were in files that an earlier writer left, or came from senders that have gone. Rows
  that such a sender sent and that were never stored count here too.

What a sender says of files and pushes is `None`: ask the writer.

The snapshot itself counts writes that reached no table: `discarded_not_established`,
`discarded_closing`, `discarded_client_closed` and `discarded_foreign_table`.

## Log what goes wrong

The client logs warnings through `logging.getLogger("transectpy")` and installs no handler. It logs
the first loss of each kind for a table at once, and the total when the run ends. The details are
fields of the record, all named `transect_...`, so give your formatter a way to show them:

```python
# logs.py
import logging
import tempfile

from telemetry import confluence, org_project, requests
from transectpy import Producer, Production


class WithFields(logging.Formatter):
    def format(self, record: logging.LogRecord) -> str:
        names = ("transect_event", "transect_kind", "transect_phase", "transect_count")
        fields = [f"{name}={vars(record)[name]}" for name in names if name in vars(record)]
        return " ".join([record.levelname, *fields])


handler = logging.StreamHandler()
handler.setFormatter(WithFields())
logging.getLogger("transectpy").addHandler(handler)

producer = Producer("shop")
with tempfile.TemporaryDirectory() as root:
    reporter = Production(
        root=root, endpoint="http://127.0.0.1:1", producer=producer, final_push=False
    )
    with (
        confluence.establish(reporter),
        confluence.get_client(org_project, {"org": "acme", "project": "shop"}) as client,
    ):
        for _ in range(3):
            client.write(requests, {"path": "/", "status": 2**63})  # Does not fit 64 bits.
```

`python logs.py` prints:

```text
WARNING transect_event=table_failure transect_kind=invalid transect_phase=onset transect_count=1
WARNING transect_event=table_failure transect_kind=invalid transect_phase=total transect_count=3
```

The classes whose names end in `Log`, such as `TableFailureLog`, name the fields of each kind of
record. The events are `table_failure`, `failed_push`, `failed_delete`, `refused_file`,
`unreadable_file`, `swept_file_lost` and `broken_connection`. The last says that two runs on a root
could not understand each other, or that the writer has no socket.

A production run logs on a thread of its own, so a slow handler holds up no write. What a handler
raises is dropped. No record gives the reason of a failed store or of an ordinary failed push.

## Set limits

Pass a `Config` to the confluence, for example
`Confluence(Config(shutdown_timeout=timedelta(seconds=10)))`. Times are `timedelta`s and sizes are
bytes. Nothing is read from the environment.

| Setting | Default | What it limits |
| --- | --- | --- |
| `queue_capacity`, `queue_byte_limit` | 10,000 rows, 64 MiB | What waits in one run. A write that finds no room is refused. |
| `max_row_size` | 256 KiB | The values of one row. |
| `file_max_age`, `file_max_size` | 5 minutes, 25 MiB | When a file is closed and can be pushed. The age varies by up to 20%. A file with 64 MiB of values in rows larger than 8 KiB closes too, however small it is. |
| `push_timeout` | 30 seconds | One push. |
| `retry_initial_wait`, `retry_max_wait` | 1 second, 60 seconds | The longest random wait after a failed push. It starts at the first and doubles to the second. |
| `shutdown_timeout` | 2 seconds | The end of the block. |
| `run_disk_limit`, `root_disk_limit` | 100 MiB, 1,000 MiB | The writer's own files, and all files in the root. Past a limit the oldest closed files are deleted and their rows counted. |

The stub `_transectpy.pyi`, which the package ships, describes every name, and your editor shows it.

## Related pages

- [How the client works](../explanation/how-the-client-works.md)
- [Glossary](../project/glossary.md)
- [Decision 0013: The client's MVP](../decisions/0013-client-mvp.md)
- [Decision 0014: One writer for every process](../decisions/0014-one-writer-for-every-process.md)
