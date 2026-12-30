# Transect

Transect is an observability tool that captures information about an application, its
runtime and its state, and publishes it so it can be queried.

This repository holds Transect's in-application client: the library a host application
links or imports. It has three crates:

- `libtransect`, the core, which holds every behaviour of the client;
- `transect`, the Rust client API;
- `transectpy`, the Python client, built as the `transectpy` wheel.

It provides no query engine, server or command-line tool.

## Status

The client's MVP is built, and nothing is published to crates.io or PyPI yet. A Python
application declares tables and writes rows. The client stores the rows in local DuckDB files
and pushes each file to a receiver over HTTP. When several processes share a root folder, one of
them stores and pushes for all.

[Use the Python client](docs/how-to/use-the-python-client.md) shows how, and
[How the client works](docs/explanation/how-the-client-works.md) says what happens inside.
[Decision 0013](docs/decisions/0013-client-mvp.md) says what the maintainer adopted.
[Decision 0014](docs/decisions/0014-one-writer-for-every-process.md) was written by the build, in the
maintainer's absence and on their direction. Its other choices wait for the maintainer to confirm
them, and it lists them, the weightiest first. The questions still open are on the
[open-decisions register](docs/project/open-decisions.md) and in the specification under
`docs/specs/`.

Linux and macOS are supported; Windows is not
([decision 0007](docs/decisions/0007-supported-platforms.md)).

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

- The handbook starts at [docs/README.md](docs/README.md).
- The Rust API reference is built locally: `just doc`, then open
  `target/doc/libtransect/index.html` or `target/doc/transect/index.html`. The Pages
  workflow publishes it from `main` only once the repository is public.
- Agents read [AGENTS.md](AGENTS.md) first.
- Changes are recorded in [CHANGELOG.md](CHANGELOG.md); vulnerabilities are reported as
  [SECURITY.md](SECURITY.md) describes.

## Licence

Apache-2.0; see [LICENSE](LICENSE).
