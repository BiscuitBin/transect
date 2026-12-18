# 02: What the build must check first

**Status:** ready-for-agent

**Blocked by:** ticket 01, Bundled DuckDB in the wheel, on every platform

**External precondition:** None beyond its blockers.

**Slice:** 0, The wheel builds and imports everywhere.

**What to build:** Each item of decision 0013's 'must check first' list is a test that runs against the bundled DuckDB on macOS and Linux, with its result written down. Anything that fails goes to the maintainer before a later ticket leans on it.

**The risk its slice retires:** It carries the highest risk: if the wheel cannot import on wolfi-base as built, that goes to the maintainer before anything else is built (decision 0013, 'What would reopen this').

**Rules of the specification it builds:** none of its own. It is something the other tickets stand on, or a check.

**Read first:**

- `.scratch/client-mvp/CONTEXT.md`, and decision 0013 in full before any client code.
- Decision 0013: 'What the build must check first', 'Left to the build'.
- Tickets 34 and 45's research files: what was already measured, and how.
- Research sweep 2: questions 1 to 3, 11 and 12.

**Acceptance criteria:**

- [ ] Each item of decision 0013's 'What the build must check first' is a test against the bundled DuckDB that runs on macOS and Linux: timestamps at the ends of the 64-bit range and in years Python's `datetime` cannot hold; `-0.0`; text holding U+0000; SQL keywords, quoted, as names of namespaces, tables and columns, and whether any other name must be reserved; what a failed close and a kill while a file is being made leave on disk; a different DuckDB version reopening a closed file between a push and its repeat; one row for each keyed slot on every key type and on a tenant-free table; a bytes column through Arrow; ticket 45's union example; the file layout on macOS.
- [ ] Where an item also concerns the `duckdb` Python package, the same values are read back with it.
- [ ] Four behaviours the research measured only outside Rust, or only for small rows, are run with the crate: a batch stored in one explicit transaction is whole or absent; a failed flush is seen and rolled back; a checkpoint before close reports its failure; and, under a memory limit the build could choose, batches of 8 MiB of values made of rows at `max_row_size` are stored up to `file_max_size`, checkpointed and closed, with the limit, the peak memory and the time written down. The last is the first measurement of storing large rows (decision 0013, 'Consequences'): the maintainer asked for it here on 2026-12-18, and ticket 23 repeats it at full size.
- [ ] Each result is written into a findings file beside the research, labelled measured, with the command that reproduces it.
- [ ] Any item that fails is taken to the maintainer before a later ticket leans on it, and this ticket's hand-back says which.
- [ ] Behaviour, its tests and its documentation land together; `just check` ends with `All checks passed and the worktree is unchanged.`
- [ ] An adversarial review by Codex or Claude Code was run on the change, and the hand-back lists each finding with its verdict, its resolution and the model that reviewed.

**Points to know:**

- These are tests of what the client relies on in its dependency. They stay in the repository as tests.
- A failure here can reopen decision 0013.
- The `duckdb` Python package joins the development environment here, pinned, with its reason: this is the first ticket that reads a file back with it.
- `just lock` and `just sync`, which reach the network, are authorised for the `duckdb` Python package, and for nothing else (the maintainer, 2026-12-18).

**Out of scope:**

- Building the store itself (ticket 08).
