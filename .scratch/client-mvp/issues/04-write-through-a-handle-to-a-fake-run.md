# 04: Write through a handle to a fake run

**Status:** ready-for-agent

**Blocked by:** ticket 03, Declare tables and run a fake reporter

**External precondition:** None beyond its blockers.

**Slice:** 1, A fake run, end to end.

**What to build:** From Python: declare a scope, open a handle with or without a tenant, and write. Every outcome a fake run can give is counted once and recorded, with its attribution and tenant. A write through a closed handle raises ClientClosedError. An application can now test its own code against the fake reporter.

**The risk its slice retires:** The shape of the core: events in, effects out, behind one lock. Everything later leans on it.

**Rules of the specification it builds:**

- Handles and the write decision (`core.admission`): `OpenClientHandle`, `CloseClientHandle`, `DiscardWriteThroughClosedHandleInPython`, `DiscardWriteWithoutRun`, `DiscardWriteToForeignTable`, `RefuseInvalidRow`, `RefuseOversizeRow`
- The fake reporter (`core.fake`): `AcceptRowOnFakeReporter`, `FakeReporterRecordsWrite`

**Read first:**

- `.scratch/client-mvp/CONTEXT.md`, and decision 0013 in full before any client code.
- Decision 0013: 'Python'.
- `CONTEXT.md`: the maintainer's answers on the Python API.
- `plan/plan.json`: `core.admission`, `core.fake`, `values.tenant`, `tests.rig`.
- `research/typing-spike.md`: why the stub types handles and writes as it does.
- `api/DECISIONS.md`: choices 21 to 24.

**Tests of the API proposal that join the repository's tests here:**

- `test_declaring.py::test_a_table_declared_during_a_run_is_usable_at_once`
- `test_diagnostics.py::test_a_snapshot_does_not_change_after_it_is_taken`
- `test_diagnostics.py::test_the_four_discards_count_since_the_confluence_was_made`
- `test_establishing.py::test_a_nested_establish_is_refused_and_the_outer_run_stays`
- `test_fake_reporter_records.py::test_a_record_names_its_table_and_component`
- `test_fake_reporter_records.py::test_a_write_that_was_not_accepted_has_no_attribution`
- `test_fake_reporter_records.py::test_each_fake_run_keeps_its_own_records`
- `test_fake_reporter_records.py::test_records_keep_the_order_of_the_writes`
- `test_run_diagnostics.py::test_counters_belong_to_a_run_and_start_at_zero`
- `test_run_diagnostics.py::test_every_counter_of_a_table_is_there`
- `test_run_diagnostics.py::test_the_latest_run_stays_readable_after_it_ends`
- `test_writing.py::test_a_closed_handle_counts_then_raises_with_or_without_a_run`
- `test_writing.py::test_a_column_in_the_wrong_dict_refuses_the_write`
- `test_writing.py::test_a_keyed_write_records_key_and_values_together`
- `test_writing.py::test_a_level_value_that_is_not_text_refuses_the_row`
- `test_writing.py::test_a_missing_level_keeps_the_row_unattributed`
- `test_writing.py::test_a_row_at_the_size_limit_is_accepted_and_one_byte_more_is_not`
- `test_writing.py::test_a_table_of_another_confluence_is_discarded`
- `test_writing.py::test_a_tenant_on_the_write_replaces_the_handles_whole_tenant`
- `test_writing.py::test_a_write_with_no_run_is_discarded_and_counted`
- `test_writing.py::test_an_accepted_write_is_recorded_with_its_values`
- `test_writing.py::test_an_extra_level_on_the_write_is_dropped_and_counted`
- `test_writing.py::test_calls_a_checker_would_refuse_are_counted_not_raised`
- `test_writing.py::test_one_handle_serves_tables_with_different_levels`
- `test_writing.py::test_python_still_raises_for_an_unknown_keyword`
- `test_writing.py::test_the_fake_reporter_has_no_queue_limit`
- `test_writing.py::test_the_handles_tenant_attributes_the_row_in_declared_order`

**Check first:**

- If ticket 03's hand-back says the rig has no `proptest` yet, and this ticket adds it for the property test `plan.json` maps to `Writing.EveryWriteIsCountedOnce`, make ticket 03's check before adding it: the pinned toolchain and the licence gate.

**Acceptance criteria:**

- [ ] `scope(TenantClass)` and `get_client()` / `get_client(scope, {...})` open a handle; opening and closing never raise.
- [ ] A write to a fake run ends in exactly one outcome, checked in the specification's order: closed handle, no run, foreign table, does not fit, too large, accepted. A fake run is never closing between two steps, so that outcome comes with ticket 08. Each is counted once in the counter its outcome names.
- [ ] A write through a closed handle is counted and then raises `ClientClosedError`, with or without a run. A write called wrongly raises nothing and is counted, as decision 0013 says. The documentation says both: that a write called wrongly shows only in a counter, and that a write through a closed handle raises even with no run.
- [ ] The tenant in force is resolved against the table's levels: attributed, unattributed or untenanted, with a dropped level counted. A tenant on the write replaces the handle's whole tenant.
- [ ] `FakeRun.recorded_writes` holds one record for each write that reached the run, with its outcome, values, attribution and tenant.
- [ ] A keyed write passes a key and its values and is recorded with both in one mapping. A scene shows an application testing its own code with the fake reporter.
- [ ] The documentation says that a handle is used only by the thread or task that opened it, and that this is not checked. A test reads the page for it.
- [ ] Each rule listed above is named by at least one test, and `just build-plan` still passes.
- [ ] Each test of the API proposal listed above has joined the repository's tests and passes.
- [ ] Behaviour, its tests and its documentation land together; `just check` ends with `All checks passed and the worktree is unchanged.`
- [ ] An adversarial review by Codex or Claude Code was run on the change, and the hand-back lists each finding with its verdict, its resolution and the model that reviewed.

**Points to know:**

- The write decision does no I/O. That is what makes 'never blocks' true.
- The checked handle and the two write signatures are as the maintainer's answers settled them (`CONTEXT.md`, "The handle's tenant"): build those as the stub has them. Four things in the stub were chosen after that answer: `api/DECISIONS.md`, choices 21 to 24. This ticket builds 21 (`scope` checks and stores nothing at run time), 23 (`get_client()` with no tenant is `Client[None]`) and 24. The maintainer approved all four on 2026-12-18 (`CONTEXT.md`, "Stub choices 21 to 24"): build them as the stub has them.
- `RefuseInvalidRow`, `RefuseOversizeRow` and `AcceptRowOnFakeReporter` raise `FailureCounted`. Raise it here, though nothing answers it yet: the rules that do are ticket 06's. Until then a failure is counted and not logged.
- `just lock` and `just sync`, which reach the network, are authorised for `proptest` and `proptest-state-machine`, if ticket 03 left them for this ticket, and for nothing else (the maintainer, 2026-12-18).

**Out of scope:**

- The other five column types, their sizes and the json text (ticket 05). The sizes of text and integer values are measured here.
- The queue: a fake run has none.
