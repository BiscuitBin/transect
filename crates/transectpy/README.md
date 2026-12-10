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
with that type. Ordinary dict literals also work at runtime.

In production, each run stores rows in local DuckDB files and sends closed files to
an HTTP receiver. For producer settings, tenant paths, diagnostics and shutdown, see
[Use the Python client](https://github.com/BiscuitBin/transect/blob/main/docs/how-to/use-the-python-client.md).

Requires CPython 3.11 or newer. The client targets Apple silicon on macOS and glibc
Linux on x86_64 and aarch64. The wheel uses the stable ABI
(`abi3-py311`) and ships with a stub and `py.typed`.

Repository: <https://github.com/BiscuitBin/transect>. Licensed under Apache-2.0. The
licence text ships in the wheel's `.dist-info/licenses/` directory.
