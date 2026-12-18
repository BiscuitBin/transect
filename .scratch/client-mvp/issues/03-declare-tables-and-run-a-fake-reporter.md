# 03: Declare tables and run a fake reporter

**Status:** ready-for-agent

**Blocked by:** None (can start immediately)

**External precondition:** Decision 0013 merged to main. The maintainer's choice of how the core's memory is shared between threads. Whoever picks this ticket up asks for it first, as "Check first" says, and starts nothing else until it is answered.

**Slice:** 1, A fake run, end to end.

**What to build:** From Python: make a confluence from a Config, declare time series and keyed state tables from TypedDicts, and enter and leave `establish(Fake())`. Bad settings and bad declarations raise. A snapshot shows the run. The core's test rig exists and checks every invariant after every step.

**The risk its slice retires:** The shape of the core: events in, effects out, behind one lock. Everything later leans on it.

**Rules of the specification it builds:**

- Confluences and tables (`core.registry`): `CreateConfluence`, `DeclareTable`, `RedeclareIdenticalTable`
- The run (`core.run`): `OpenCountersForLateTable`, `EstablishFakeReporter`, `AttachRun`, `BeginClosing`, `FinishClosing`

**Read first:**

- `.scratch/client-mvp/CONTEXT.md`, and decision 0013 in full before any client code.
- Decision 0013: 'What is adopted', 'Python', 'What code is authorised'.
- The API proposal: the stub and `DECISIONS.md`.
- `plan/plan.json`: the parts, and the components `core.registry`, `core.run`, `core.counters`, `ports.clock`, `drivers.system`, `host.declare`, `tests.rig`.
- Research sweep 4: reading a TypedDict at run time.

**Tests of the API proposal that join the repository's tests here:**

- `test_declaring.py::test_a_bool_is_not_an_int`
- `test_declaring.py::test_a_key_may_not_be_a_float_or_json`
- `test_declaring.py::test_a_malformed_component_is_refused`
- `test_declaring.py::test_a_name_outside_the_grammar_is_refused`
- `test_declaring.py::test_a_refused_declaration_during_a_run_still_raises`
- `test_declaring.py::test_a_reserved_namespace_is_refused`
- `test_declaring.py::test_a_size_below_one_is_refused`
- `test_declaring.py::test_a_tenant_level_may_not_share_a_columns_name`
- `test_declaring.py::test_a_time_of_zero_is_refused`
- `test_declaring.py::test_defaults_are_the_documented_limits`
- `test_declaring.py::test_every_column_type_is_declared_from_its_annotation`
- `test_declaring.py::test_optional_with_none_on_a_required_field_is_refused`
- `test_declaring.py::test_redeclaring_the_same_table_gives_it_back`
- `test_declaring.py::test_redeclaring_with_a_difference_is_refused`
- `test_declaring.py::test_the_longest_wait_is_not_below_the_first`
- `test_declaring.py::test_the_queue_must_hold_two_of_the_largest_row`
- `test_diagnostics.py::test_a_new_confluence_reports_zeros_and_no_run`
- `test_diagnostics.py::test_there_is_no_other_channel`
- `test_establishing.py::test_establish_yields_the_run_and_its_id`
- `test_establishing.py::test_one_establish_after_another_is_a_new_run`
- `test_fake_reporter_records.py::test_a_fake_reporter_takes_no_setting`
- `test_run_diagnostics.py::test_a_fake_run_has_no_production_fields`
- `test_writing.py::test_there_is_no_way_to_delete_an_entry`

**Check first:**

- How the core's memory is shared between threads is the maintainer's to choose, and they have not chosen: ask before anything is built. On 2026-12-18 they asked why there is a lock at all, and answered: "I want to dig into this and consider lock free solutions or at least a solution that keeps the lock out of the critical path. That said we do want to keep the mvp as simple as reasonable". Bring them the courses and what each costs: one lock around one state machine, several locks, one thread that owns the state and takes messages, and a write that takes no lock. `CONTEXT.md` has their words. `reviews/advice-on-the-lock-and-closed-files-astra.md` and its `-neon.md` hold the advice asked that day: both advise one lock, from reading, and neither measured anything. Where this ticket says "behind one lock", in its slice's risk and in its first criterion, that is the plan's working shape, and it changes with their answer.
- The open-decisions entry on arithmetic overflow comes due with the first counters and positions. Take it to the maintainer in this ticket; do not choose.
- Under `from __future__ import annotations`, on Python 3.11 (the wheel's floor, `python_floor` in the `Justfile`) and on the pinned 3.14: `__required_keys__` before and after the hints are resolved, and exactly which function-local TypedDicts `typing.get_type_hints` cannot resolve. Sweep 4, question 4 measured `NameError` "for local types"; this repository has run it on 3.14 only.
- The run id's random bits come due here, with the first fake run. Read `Cargo.lock` as it stands. If ticket 01 has landed, confirm `getrandom` is already in it through the `duckdb` crate (sweep 1, question 3 counted it; not checked here). If it has not, `getrandom` is a crate new to the lock. Either way it is a direct dependency and needs its reason under decision 0005.
- Before the rig's manifest names `proptest` or `proptest-state-machine`: that each resolves on the pinned toolchain and passes the licence gate. Sweep 1, question 10 read both and this repository has checked neither. `plan.json` asks for a property test in this slice already (`Writing.EveryWriteIsCountedOnce`), so they are due by ticket 04. If the rig starts without them, say so in the hand-back, and the ticket that adds them makes this check.

**Acceptance criteria:**

- [ ] A confluence is made from a `Config`; each of the twelve limits below its minimum, or of the wrong type, raises as the stub says.
- [ ] `time_series` and `keyed_state` declare a table from TypedDicts. Every refusal of a declaration raises `DeclarationError`; an identical redeclaration returns the same table; a snapshot state table is refused.
- [ ] `establish(Fake())` yields a run with an id, a second establish inside it raises `EstablishError`, and one after it starts a new run.
- [ ] `diagnostics()` returns a snapshot with the confluence's counters and the run's, all at zero.
- [ ] The core takes events and gives effects behind one lock, and reads no clock, file or socket. A test rig drives it with scripted events and checks every invariant that can already be broken after every step.
- [ ] The core's rules built here are each driven in the test rig, not only through Python.
- [ ] The stub gains exactly the names built here, as the proposal has them, and `just py-stubtest` passes. Choices 1 to 20 of `api/DECISIONS.md` are the maintainer's. Choice 22, which this ticket builds (a tenant-free table is `Table[Row, None]`), was chosen after their answer, and they approved it on 2026-12-18 (`CONTEXT.md`, "Stub choices 21 to 24").
- [ ] Each rule listed above is named by at least one test, and `just build-plan` still passes.
- [ ] Each test of the API proposal listed above has joined the repository's tests and passes.
- [ ] Behaviour, its tests and its documentation land together; `just check` ends with `All checks passed and the worktree is unchanged.`
- [ ] An adversarial review by Codex or Claude Code was run on the change, and the hand-back lists each finding with its verdict, its resolution and the model that reviewed.

**Points to know:**

- Everything later leans on the core's shape. Keep it one machine: an event in, one step, work for the outside out.
- Under `from __future__ import annotations` a TypedDict's `__required_keys__` is wrong until its hints are resolved, so resolve them first. A declaration whose annotations cannot be resolved is refused with `DeclarationError`, not misread. The case sweep 4, question 4 measured is a class defined inside a function whose annotations name something local to that function. A function-local TypedDict whose annotations all resolve is read like any other.
- `just lock` and `just sync`, which reach the network, are authorised for `getrandom`, and for `proptest` and `proptest-state-machine` if the rig takes them here, and for nothing else (the maintainer, 2026-12-18).

**Out of scope:**

- Handles and writes (ticket 04).
- A production reporter (ticket 07).
