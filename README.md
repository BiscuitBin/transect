# Transect

Transect is an observability tool that captures information about an application, its
runtime and its state, and publishes it so it can be queried.

This repository holds Transect's in-application client: the library a host application
links or imports. It has three crates:

- `libtransect`, the core that manages runs, stores rows and pushes files;
- `transect`, the Rust client API;
- `transectpy`, the Python client, built as the `transectpy` wheel.

It provides no query engine, server or command-line tool.

## Status

The client MVP is implemented. Python hosts can write time series and keyed state
to local DuckDB files for delivery over HTTP, or capture writes in memory for tests.
Nothing is published to crates.io or PyPI. The MVP scope is recorded in
[decision 0013](docs/decisions/0013-the-client-mvp.md).

The client targets Apple silicon on macOS and glibc Linux on x86_64 and aarch64.

## Quick start

Install the prerequisites listed in
[Develop locally](docs/how-to/develop-locally.md): rustup, pixi and just. Then, from a
clone:

```console
just initialize
just check
```

`just check` ends with `All checks passed and the worktree is unchanged.` The
[clone-to-green tutorial](docs/tutorials/clone-to-green.md) walks through the first run.

## Documentation

- To instrument an application, start with [Use the Python client](docs/how-to/use-the-python-client.md).
- The handbook starts at [docs/README.md](docs/README.md).
- The Rust API reference is built locally: `just doc`, then open
  `target/doc/libtransect/index.html` or `target/doc/transect/index.html`. The Pages
  workflow publishes it from `main` only once the repository is public.
- Agents read [AGENTS.md](AGENTS.md) first.
- Changes are recorded in [CHANGELOG.md](CHANGELOG.md); vulnerabilities are reported as
  [SECURITY.md](SECURITY.md) describes.

## Licence

Apache-2.0; see [LICENSE](LICENSE).
