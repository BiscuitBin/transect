# transectpy

`transectpy` captures application time series and keyed state. Declare tables once on a
confluence. Establish a reporter around the work and open a client on each thread or task
that writes rows.

```python
from typing import TypedDict

from transectpy import Confluence, Fake


class Reading(TypedDict):
    count: int


confluence = Confluence()
readings = confluence.time_series(Reading, namespace="app", name="readings", tenant=None)
fake = Fake()
with confluence.establish(fake) as run, confluence.get_client() as client:
    client.write(readings, Reading(count=1))

assert fake.records[0]["outcome"] == "accepted"
snapshot = confluence.diagnostics()["run"]
assert snapshot is not None and snapshot["run_id"] == run.id
```

With strict mypy, construct rows with their declared `TypedDict` or annotate a variable
with that type. Ordinary dict literals also work at runtime. Use `NotRequired` for optional
columns and `transectpy.Json` for JSON values. A keyed table takes two `TypedDict` classes,
one for its key and one for its values. Its write takes those same two dictionaries. A
tenant scope declares required `str` levels in order. A tenant supplied to a write
replaces the path bound to its client.

For production, pass `Production(root, endpoint, Producer("service"), final_push=True)`
to `establish`. The run spools DuckDB files under the root and sends closed files to the
HTTP endpoint. Leaving the block drains the writer and delivers its logs. Omitting
`Producer.host` or `Producer.pid` detects the value at establish. Pass `None` to omit it.
`Config` accepts keyword arguments. Counts and byte limits take positive integers.
Durations take seconds as positive integers or finite floats, rounded to nanoseconds.

Writes return `None`. Inspect `diagnostics()` for counts and `Fake.records` for individual
outcomes. A closed handle counts its discard and raises `ClientClosedError`. Diagnostic
instants and fake timestamp values are integer UTC microseconds. The standard Python
logger `transectpy` emits structured records, including `event` and, on table losses,
`namespace` and `table_name`.

Requires CPython 3.11 or newer on Linux or macOS. The wheel uses the stable ABI
(`abi3-py311`) and ships with a stub and `py.typed`.

Repository: <https://github.com/BiscuitBin/transect>. Licensed under Apache-2.0. The
licence text ships in the wheel's `.dist-info/licenses/` directory.
