# 11: Keyed state

**Status:** ready-for-agent

**Blocked by:** ticket 10, One file, pushed, confirmed and deleted

**External precondition:** None beyond its blockers.

**Slice:** 4, Keyed state.

**What to build:** A keyed state table keeps one row for each slot in a file, the one with the highest position, and the receiver holds the latest value for each key within each tenant.

**The risk its slice retires:** The risk is low, since ticket 45 measured the SQL. It comes before the tasks because the done check's first case writes keyed tables.

**Rules of the specification it builds:**

- Batches (`core.batch`): `StoreSupersededKeyedRow`, `ReplaceKeyedValue`

**Read first:**

- `.scratch/client-mvp/CONTEXT.md`, and decision 0013 in full before any client code.
- Decision 0013: 'Python' (Rows), 'Left to the build'.
- Ticket 45's research file: check C10.
- `plan/plan.json`: `core.batch`.

**Tests of the API proposal that join the repository's tests here:**

- `test_storing.py::test_a_keyed_table_holds_one_row_for_each_slot_in_a_file`

**Acceptance criteria:**

- [ ] A write to a keyed state table passes a key and its values, and takes a place in the queue like any other row.
- [ ] Within one file a keyed table holds one row for each slot: equal tenant and key, or unattributed, or untenanted. It is the row with the highest position, whatever the order of storing.
- [ ] A superseded row still counts as stored. Values in different files are all sent, and the receiver keeps the one with the higher position, comparing positions within one run only.
- [ ] The store keeps one row for each slot with no constraint or index, in the batch's own transaction.
- [ ] The same holds read back from the file and from the receiver.
- [ ] Each rule listed above is named by at least one test, and `just build-plan` still passes.
- [ ] Each test of the API proposal listed above has joined the repository's tests and passes.
- [ ] Behaviour, its tests and its documentation land together; `just check` ends with `All checks passed and the worktree is unchanged.`
- [ ] An adversarial review by Codex or Claude Code was run on the change, and the hand-back lists each finding with its verdict, its resolution and the model that reviewed.

**Points to know:**

- Ticket 45 measured the way to do it: reduce the batch to its latest row for each slot, delete what it replaces, insert. `MERGE INTO` was 2.6 to 10.1 times slower.

**Out of scope:**

- Snapshot state tables: their declaration stays refused.
- Deleting an entry: there is no delete.
