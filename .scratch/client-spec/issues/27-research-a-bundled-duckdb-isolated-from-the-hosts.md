# 27: Research a bundled DuckDB isolated from the host's

**Status:** ready-for-agent

**Blocked by:** None (can start immediately).

**External precondition:** Web research must be authorised in the session that picks this up.

**What to build:** The maintainer can see what it takes for a Rust library and a Python extension module to carry their own copy of DuckDB, and what happens when the host's process also loads a DuckDB of another version, before anything about the storage engine is decided. This ticket delivers findings. It recommends no answer, does not edit the specification and adds no code.

The maintainer wrote the idea down on 2026-12-02, in `notes.md` at the repository root, as text that was never committed and is no longer there, so the first paragraph of its first note is quoted here in full, as written: "We want use rust in part so that (if we use DuckDB) we can compile a single statically linked binary. Ideally this should allow us to have a version of DuckDB that is different from the host (e.g. a Python user might be using DuckDB for other purposes, we do not want to affect what version they use / depend on.)."

Everything in this ticket is conditional, as the note is: "if we use DuckDB". DuckDB is a leaning, recorded under "Leanings, not decisions" in `CONTEXT.md`, and is cited as a leaning. The ticket does not ask whether DuckDB should be used. It asks what the note's wish would take if it were.

Where this sits. The specification excludes it: its "Excludes" block lists "The on-disk form of the local databases, which is private to the client." No rule there names a storage engine.

What the repository says today. Check each before relying on it:

- **The storage engine is a leaning.** `CONTEXT.md`, "Leanings, not decisions": DuckDB was named once as a possibility, and the local databases' on-disk format is undecided and is not an entry on any register. `rough_ideas.md` lists "the local table format (DuckDB files or another columnar format)" in the paragraph of "Open questions" that begins "Not yet discussed".
- **Crate direction.** `transectpy` depends on `transect`, which depends on `libtransect`, and PyO3 appears only in `crates/transectpy` (decision 0003). Every behaviour of the client lives in the core.
- **Dependencies.** No dependency is added without a decision note, and the lockfiles are the pin (decision 0005). This ticket adds none.
- **Targets and wheels.** Six targets are intended to ship: glibc and musl Linux on x86_64 and aarch64, and macOS on x86_64 and arm64. Wheels are stable-ABI (`abi3`) with a Python 3.11 floor. Two platforms are gated (decision 0007). Whether free-threaded wheels are also built is the entry "Free-threaded wheels" on `docs/project/open-decisions.md`.
- **What was read about DuckDB.** `research/17-platform-facts.md`, P10, covers more than one process on one file and fork, and its bearing on ticket 08 infers from source what the instance cache of DuckDB's Python client does in a forked child. P10 also records the write-ahead log DuckDB writes beside a database file and the temporary directory an instance keeps for what does not fit in memory, and quotes a maintainer of DuckDB's Python client on work towards an extension with no global state. P11 gives SQLite for contrast. Neither P10 nor P11 covers how DuckDB is linked, two copies in one process, or its storage format across versions.

What to investigate:

- **Linking.** How DuckDB is linked into a Rust library and into a Python extension module: a bundled build from source, a prebuilt library, static or dynamic, and what DuckDB's own authors and the authors of its Rust and Python packages say about each, and why.
- **Two copies in one process.** What happens when a second DuckDB of another version is loaded or linked into a process that already holds one, or the other way round, for each of the two audiences decision 0003 names: a Python host that has imported the `duckdb` Python package, and a Rust host whose own dependencies include DuckDB. For each: symbol visibility and namespacing on each platform, global state, extension loading and where extensions are found, and anything either copy writes outside its own database files.
- **Storage format across versions.** What DuckDB promises about reading and writing a database file with another version. The specification keeps the on-disk form private to the client, and whether a collector receives the files as they are on disk is undecided (`CONTEXT.md`, "Leanings, not decisions").
- **The six targets and abi3.** What of the above holds on glibc, musl and macOS, on both architectures, and under the stable ABI. Where free-threaded Python changes an answer, say so.
- **Costs.** Wheel size, build time and what a build needs, such as a compiler or a toolchain beyond Rust's, as the sources state them. A number nobody states is a measurement follow-up, not a finding.
- **Comparable packages.** How Python packages and Rust crates that embed a native engine or a large native library keep it from colliding with the host's copy, and their stated why. Include at least one that chose otherwise: one that shares the host's copy, or one that accepts the conflict.
- **"Single statically linked binary".** What the phrase can mean for the Python extension module a wheel carries, which is a shared library the interpreter loads, as against a Rust binary, and which of the note's two wishes each meaning serves.

Where to start: `research/17-platform-facts.md`, P10 and P11, for what is already read and at which DuckDB version. Decisions 0003, 0005 and 0007 under `docs/decisions/`. The entry "Free-threaded wheels" on `docs/project/open-decisions.md`.

Related open questions: none on the storage engine, at the time of writing. No open question in the specification and no entry on `docs/project/open-decisions.md` names the storage engine, DuckDB or how an engine is linked, and this ticket invents none; check both before relying on that. Say in the research file what the findings would bear on if such a question were raised, and leave raising it to the maintainer. Three that exist are the nearest, by gist: open question 6, what establish does with local databases a previous run left in the same location; open question 15, the form a hand-over is carried in; and the entry "Free-threaded wheels" on `docs/project/open-decisions.md`. Say what the findings bear on for each, and resolve none.

**Research file:** `research/27-a-bundled-duckdb-isolated-from-the-hosts.md`, created by the agent that works this ticket. `CONTEXT.md`'s table of research files lists it. Follow "Citing a comparable" in `CONTEXT.md`: a comparable justifies only with a reason its authors stated and an argument that the reason fits this client; otherwise it informs. A fit that rests on an Inferred step only informs.

**Adversarial review:** Follow `.scratch/client-spec/REVIEW.md` with the lenses for research, sources and reasoning, at two key moments: after the findings are drafted and before any fit verdict is written; and before hand-back. Questions to put to the reviewers:

1. Does each source say what the research file claims, and is every quotation verbatim? Is each "why" stated by the project's own authors?
2. Is anything about linking, symbol visibility or two copies in one process given as verified where only a build or a measurement could show it?
3. Does each fit argument face the differences: an in-process library whose host, in Python or in Rust, may load or link its own DuckDB, abi3 wheels for six targets, and a storage engine that is a leaning and not a decision?
4. Does the file recommend or imply a storage engine, a way of linking one or a packaging choice, or an answer to open question 6 or 15 or to the entry "Free-threaded wheels"?

- [ ] Linking, two copies in one process, storage format across versions, the six targets and abi3, costs, comparable packages and the meanings of "single statically linked binary" are each covered, each comparable with every field under "Citing a comparable" in `CONTEXT.md`
- [ ] At least one comparable that chose otherwise is recorded with its why
- [ ] Each claim only a measurement or a build could settle is listed as a follow-up, with what would be measured or built and on what data or targets; none is measured or built here
- [ ] DuckDB is cited as a leaning throughout, and the file says what the findings bear on for open questions 6 and 15 and for the entry "Free-threaded wheels", resolves none, and recommends no engine, no way of linking and no packaging choice
- [ ] A "Hand-back" section appended to this ticket summarises the findings and points to the research file
- [ ] The adversarial review ran at each key moment as `REVIEW.md` says, and the hand-back lists every finding with its verdict, its resolution and the reviewing model
- [ ] No tracked file other than this ticket and its research file is changed, and no code is added
