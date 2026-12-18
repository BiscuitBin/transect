# 14: A full queue

**Status:** ready-for-agent

**Blocked by:** ticket 06, The host log; ticket 08, One row to disk

**External precondition:** None beyond its blockers.

**Slice:** 6, A full queue and a hard stop.

**What to build:** When the queue is full, a write is refused if its own table holds most, and otherwise accepted by evicting the oldest row of the table that does. Neither limit is ever passed, and every refused or evicted row is counted on the right table.

**The risk its slice retires:** Every 'late' answer is a rule. Most can only be reached in the rig.

**Rules of the specification it builds:**

- Handles and the write decision (`core.admission`): `RefuseRowWhenQueueFull`, `AcceptRowByEvicting`
- The queue (`core.queue`): `EvictQueuedRow`

**Read first:**

- `.scratch/client-mvp/CONTEXT.md`, and decision 0013 in full before any client code.
- Ticket 38's hand-back: the queue rule.
- `plan/plan.json`: `core.queue`, `core.admission`.

**Tests of the API proposal that join the repository's tests here:**

- `test_host_log.py::test_a_burst_logs_its_losses_once_each`
- `test_storing.py::test_a_full_queue_refuses_the_fullest_table_and_evicts_for_the_others`

**Acceptance criteria:**

- [ ] A write that would pass the row limit or the byte limit is refused if its own table holds most, or is tied for most, by the limit that would be passed.
- [ ] Otherwise it is accepted, and the oldest rows of the other table that holds most are evicted until it fits both limits. It never evicts from the writing table.
- [ ] Each refused row is counted as `rejected_queue_full` on its table and each evicted row as `lost_evicted` on its own table, and the first of each is logged.
- [ ] A property test shows neither limit is ever passed and every write is counted once.
- [ ] The refusal and the eviction are shown in the core's tests, which fill the queue themselves. Nothing in Python can hold the data writer, so no Python test requires a row to be refused or evicted: `test_a_full_queue_refuses_the_fullest_table_and_evicts_for_the_others` asserts only what holds at any pace of the writer.
- [ ] A burst on a production run with small limits logs each kind of loss once for each table.
- [ ] Each rule listed above is named by at least one test, and `just build-plan` still passes.
- [ ] Each test of the API proposal listed above has joined the repository's tests and passes.
- [ ] Behaviour, its tests and its documentation land together; `just check` ends with `All checks passed and the worktree is unchanged.`
- [ ] An adversarial review by Codex or Claude Code was run on the change, and the hand-back lists each finding with its verdict, its resolution and the model that reviewed.

**Out of scope:**

- The shutdown limit (ticket 15).
