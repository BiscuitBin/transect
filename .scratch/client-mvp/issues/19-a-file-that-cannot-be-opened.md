# 19: A file that cannot be opened

**Status:** ready-for-agent

**Blocked by:** ticket 13, A killed task's rows arrive; ticket 16, The receiver misbehaves

**External precondition:** None beyond its blockers.

**Slice:** 8, The store fails.

**What to build:** A file that cannot be read is counted once as unreadable, logged once, and deleted. Its rows are counted only if it is the run's own.

**The risk its slice retires:** DuckDB's own disk faults cannot be made from Rust (sweep 1), so these rules are proved in the rig and the driver's reading of errors is the part left exposed.

**Rules of the specification it builds:**

- Leftover files (`core.leftover`): `MarkUnclosedSweptFileUnreadable`, `MarkFileUnreadable`, `MarkClosedFileUnreadable`

**Read first:**

- `.scratch/client-mvp/CONTEXT.md`, and decision 0013 in full before any client code.
- Decision 0013: 'How the client reports its own failures'.
- Ticket 39's hand-back: 'Damaged file'.
- `plan/plan.json`: `core.leftover`.

**Acceptance criteria:**

- [ ] A leftover that cannot be opened is counted once as an unreadable database for the run that found it, logged once with the reason, and deleted.
- [ ] A run's own unreadable file has its stored rows counted as `lost_after_store`. A swept one adds no rows: nobody can tell how many it held.
- [ ] A closed file found unreadable when it is read for a push first ends that attempt as a failure, then is marked unreadable.
- [ ] Each case is driven in the core's test rig, and one damaged file is made for real and swept.
- [ ] Each rule listed above is named by at least one test, and `just build-plan` still passes.
- [ ] Behaviour, its tests and its documentation land together; `just check` ends with `All checks passed and the worktree is unchanged.`
- [ ] An adversarial review by Codex or Claude Code was run on the change, and the hand-back lists each finding with its verdict, its resolution and the model that reviewed.

**Out of scope:**

- A file that is merely not yet recovered (ticket 13).
