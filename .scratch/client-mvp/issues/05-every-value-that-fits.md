# 05: Every value that fits, and every one that does not

**Status:** ready-for-agent

**Blocked by:** ticket 04, Write through a handle to a fake run

**External precondition:** None beyond its blockers.

**Slice:** 1, A fake run, end to end.

**What to build:** All seven column types take exactly the Python values decision 0013's table says fit, and refuse the rest with nothing converted. A json value becomes the same text every time. A row's size in value bytes is measured, and a row over the limit is refused.

**The risk its slice retires:** The shape of the core: events in, effects out, behind one lock. Everything later leans on it.

**Rules of the specification it builds:** none of its own. It is something the other tickets stand on, or a check.

**Read first:**

- `.scratch/client-mvp/CONTEXT.md`, and decision 0013 in full before any client code.
- Decision 0013: the 'Values' table.
- Ticket 38's hand-back: 'Python row shape, typed keys, API, and value rules', as ticket 41 changed it.
- `plan/plan.json`: `values.rows`, `values.json`, `host.convert`.
- Research sweep 1: question 6.

**Tests of the API proposal that join the repository's tests here:**

- `test_writing.py::test_a_time_is_kept_as_its_instant_and_cut_to_the_microsecond`
- `test_writing.py::test_none_in_an_optional_column_is_leaving_it_out`
- `test_writing.py::test_values_that_do_not_fit_drop_the_whole_write`
- `test_writing.py::test_values_that_fit`

**Check first:**

- The float and integer spellings the research measured for the json text: `-0.0`, `1e21`, the ends of the 64-bit range. The exponent form is left to the build by decision 0013: choose it here and say so.

**Acceptance criteria:**

- [ ] Each of the seven column types takes exactly the values in decision 0013's 'Fits / Does not fit' table, subclasses such as `StrEnum` and `IntEnum` included, and refuses the rest. Nothing is converted.
- [ ] `None` in an optional column is the same as leaving it out, and does not fit a required one.
- [ ] A timestamp is kept as its instant in UTC and cut to the microsecond, and the documentation says so.
- [ ] A json value becomes text with sorted keys, the same bytes every time, for nesting up to 128 levels; NaN, infinity, a key that is not text and a circular value are refused.
- [ ] A row's size in value bytes is measured for all seven types, on what ticket 04 built for text and integers: a row of exactly `max_row_size` is accepted and one byte more is refused and counted as oversize.
- [ ] The value functions are fuzzed for panics.
- [ ] Each test of the API proposal listed above has joined the repository's tests and passes.
- [ ] Behaviour, its tests and its documentation land together; `just check` ends with `All checks passed and the worktree is unchanged.`
- [ ] An adversarial review by Codex or Claude Code was run on the change, and the hand-back lists each finding with its verdict, its resolution and the model that reviewed.

**Points to know:**

- The research recommends our own encoder over `ryu` and `itoa`. Each is a dependency that needs its reason.
- `just lock` and `just sync`, which reach the network, are authorised for `ryu` and `itoa`, and for nothing else (the maintainer, 2026-12-18).

**Out of scope:**

- Storing these values (ticket 08).
