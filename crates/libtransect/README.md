# libtransect

Transect is an observability tool that captures information about an application, its
runtime and its state, and publishes it so it can be queried.

`libtransect` is the core of Transect's in-application client, where every behaviour
of the client will live. The `transect` Rust client API and the `transectpy` Python
binding are built on it, never the reverse.

The client is being built. So far a host can declare tables, establish a run of the fake
reporter, write rows and read the counters. Nothing stores or pushes a row yet.

Run `just doc` from the repository root and open `target/doc/libtransect/index.html`
for the API reference; the tested example lives in rustdoc. The handbook starts at
`docs/README.md` in the repository.

Requires Rust 1.99 or newer. Licensed under Apache-2.0. Repository:
<https://github.com/BiscuitBin/transect>.
