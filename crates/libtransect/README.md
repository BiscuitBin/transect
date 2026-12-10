# libtransect

Transect is an observability tool that captures information about an application, its
runtime and its state, and publishes it so it can be queried.

`libtransect` is the core of Transect's in-application client, where every behaviour
of the client will live. The `transect` Rust client API and the `transectpy` Python
binding are built on it, never the reverse.

Use a `Confluence` to declare time series or keyed state tables and establish a run.
A client handle accepts a bound tenant path and a write can override it. Production
writes share a bounded queue and a DuckDB writer. Ending the run closes its file and
optionally pushes it to the receiver. A fake run records the same write decisions in
memory. Read `Confluence::diagnostics` to inspect lifetime discards and the latest run.

Run `just doc` from the repository root and open `target/doc/libtransect/index.html`
for the API reference; the tested example lives in rustdoc. The handbook starts at
`docs/README.md` in the repository.

Requires Rust 1.99 or newer. Licensed under Apache-2.0. Repository:
<https://github.com/BiscuitBin/transect>.
