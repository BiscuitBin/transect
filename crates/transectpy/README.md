# transectpy

`transectpy` is the Python client of Transect. Transect is an observability tool that
captures information about an application, its runtime and its state, and publishes it
so it can be queried. The package is built from the Rust core with PyO3.

Declare tables at import time, establish a run for the life of the process, and write rows
from any thread:

```python
from typing import TypedDict

from transectpy import Confluence, Producer, Production


class Request(TypedDict):
    path: str
    status: int


confluence = Confluence()
requests = confluence.time_series(Request, namespace="web", name="requests", tenant=None)

reporter = Production(
    root="/var/lib/web/transect",
    endpoint="http://collector:8080",
    producer=Producer("web"),
)
with confluence.establish(reporter), confluence.get_client() as client:
    client.write(requests, {"path": "/", "status": 200})
```

A write never waits for a row to be stored or pushed, and raises only after its handle's block
has ended. Rows are stored
in DuckDB files under `root`, and each closed file is pushed to the receiver. One run on a
root folder writes the files, and the other processes send it their rows: establish the
process that lives longest first. What could not be stored or pushed is counted in
`confluence.diagnostics()` and logged through `logging.getLogger("transectpy")`.

For an application's own tests, establish `Fake()` and read `recorded_writes` of the run it
gives. Nothing is stored and no thread starts.

Requires CPython 3.11 or newer on Linux or macOS. The wheel uses the stable ABI
(`abi3-py311`) and ships fully typed, with a stub and `py.typed`.

Repository: <https://github.com/BiscuitBin/transect>. Licensed under Apache-2.0; the
licence text ships in the wheel's `.dist-info/licenses/` directory.
