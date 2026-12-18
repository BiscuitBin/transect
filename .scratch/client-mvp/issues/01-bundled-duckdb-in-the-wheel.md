# 01: Bundled DuckDB in the wheel, on every platform

**Status:** ready-for-agent

**Blocked by:** None (can start immediately)

**External precondition:** Decision 0013 merged to main.

**Slice:** 0, The wheel builds and imports everywhere.

**What to build:** The wheel is built with DuckDB compiled in for arm64 macOS and for glibc Linux on x86_64 and aarch64, and `import transectpy` works on each and on a plain wolfi-base with Python added. The licence gate passes with the new crates, and the targets that decision 0013 dropped are gone from the gates.

**The risk its slice retires:** It carries the highest risk: if the wheel cannot import on wolfi-base as built, that goes to the maintainer before anything else is built (decision 0013, 'What would reopen this').

**Rules of the specification it builds:** none of its own. It is something the other tickets stand on, or a check.

**Read first:**

- `.scratch/client-mvp/CONTEXT.md`, and decision 0013 in full before any client code.
- Decision 0013: 'The local store', 'Platforms', 'What code is authorised', 'Consequences'.
- `research/README.md`: the rows on the crate's default features and on `wolfi-base`.
- Research sweeps 2 (question 14), 3 (question 7) and 5 (questions 8 and 9).

**Check first:**

- Does the wheel find `libstdc++` on `wolfi-base`? Three research sweeps say a bare image has none. Sweep 5, question 8, measured that Python added with `apk add python-3.x` brings it in by accident, through `mpdecimal`, and that Python added with `uv` does not. Try the import both ways, and list the shared libraries the module loads. If it fails either way, stop and take the choices to the maintainer: require the library in the image, link it statically, or change the platform statement.
- How many threads the bundled engine starts on our own build with one DuckDB thread set, and again with `async_threads=0` as well. Sweep 2, question 5, measured on the Python wheel that the second setting removes the rest.

**Acceptance criteria:**

- [ ] The wheel for arm64 macOS, x86_64 glibc Linux and aarch64 glibc Linux contains DuckDB 2.0.1, compiled from source and linked statically through the `duckdb` crate with its default features off and `bundled` and `appender-arrow` on.
- [ ] `import transectpy` succeeds on each platform and on a plain `wolfi-base` image with Python added, each way the check above tried, and a test proves the module really links DuckDB (it reads the engine's version through the core).
- [ ] What the wheel needs at run time is written down for each platform: every shared library it loads, and the oldest macOS it runs on.
- [ ] Every new crate has its reason beside its range in the manifest, and the licence gate passes.
- [ ] The targets decision 0013 dropped are gone from the licence gate and the release workflow, and the supported-platforms page agrees.
- [ ] The build's time and peak memory on each CI runner are recorded, with the number of compiler jobs used.
- [ ] Behaviour, its tests and its documentation land together; `just check` ends with `All checks passed and the worktree is unchanged.`
- [ ] An adversarial review by Codex or Claude Code was run on the change, and the hand-back lists each finding with its verdict, its resolution and the model that reviewed.

**Points to know:**

- The module gains no public name. The check that DuckDB is linked is a test, not an API.
- aarch64 Linux needs an ARM builder or a C++ cross-compiler (decision 0013, 'Consequences').
- `just lock` and `just sync`, which reach the network, are authorised for the `duckdb` crate and what it brings, and for nothing else (the maintainer, 2026-12-18).

**Out of scope:**

- Any behaviour of the client.
- musl Linux and x86_64 macOS.
