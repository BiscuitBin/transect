# transect

Transect is an observability tool that captures information about an application, its
runtime and its state, and publishes it so it can be queried.

`transect` is the Rust client API of Transect's in-application client. It gives the names of
the `libtransect` core, unchanged, and holds no behaviour of its own. The Python client is
built on it. No Rust host is supported yet, so it can still change.

A host can declare tables, write rows and read the counters. A fake run keeps every write
for a test to read, and a production run stores the rows in database files and pushes each
file to a receiver.

Run `just doc` from the repository root and open `target/doc/transect/index.html` for
the API reference; the tested example lives in rustdoc. The handbook starts at
`docs/README.md` in the repository.

Requires Rust 1.99 or newer. Licensed under Apache-2.0. Repository:
<https://github.com/BiscuitBin/transect>.
