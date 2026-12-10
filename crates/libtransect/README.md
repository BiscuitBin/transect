# libtransect

Transect is an observability tool that captures information about an application, its
runtime and its state, and publishes it so it can be queried.

`libtransect` implements the behaviour of Transect's in-application client. The Python
binding uses the core through the `transect` Rust facade.

Use a `Confluence` to declare time series or keyed state tables and establish a run.
A client handle accepts a bound tenant path and a write can override it. Production
writes share a bounded queue. A writer stores batches in DuckDB and closes files
as they reach their age or size limit. The run pushes closed files to the receiver
oldest first. Sweeping also delivers files that earlier runs left under the same
root. A fake run records writes and their outcomes in memory. Read
`Confluence::diagnostics` to inspect lifetime discards and the latest run.

Run `just doc` from the repository root and open `target/doc/libtransect/index.html`
for the API reference and tested examples. The handbook starts at
`docs/README.md` in the repository.

Requires Rust 1.99 or newer. Licensed under Apache-2.0. Repository:
<https://github.com/BiscuitBin/transect>.
