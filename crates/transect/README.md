# transect

Transect is an observability tool that captures information about an application, its
runtime and its state, and publishes it so it can be queried.

`transect` is the Rust client API of Transect's in-application client: the facade the
Python binding uses to declare tables, establish a run, write rows and read diagnostics.
It re-exports these types from `libtransect`.

Run `just doc` from the repository root and open `target/doc/transect/index.html` for
the API reference; the tested example lives in rustdoc. The handbook starts at
`docs/README.md` in the repository.

Requires Rust 1.99 or newer. Licensed under Apache-2.0. Repository:
<https://github.com/BiscuitBin/transect>.
