# How tickets 34 to 42, 44 and 45 were reviewed as drafts

This is not the review each ticket requests.

## Round 1, 2026-12-07

Round 1 read six drafts at `0cbe921`, under their first numbers. After it, the maintainer asked for one measuring ticket per storage candidate, and the tickets were renumbered. The numbers in this section are the first ones: 34 is now 34 to 37 with `STORAGE-MEASUREMENTS.md`, 35 is now 39, 36 is now 38, 37 is now 40, 38 is now 41, and 39 is now 42.

- **Conformance:** Codex with Astra (`gpt-6-astra`, high effort), read-only, session `01a2533c-e0b6-7692-86bc-528357b5c641`. Triaged by a Claude Code subagent on Sonnet 5.5.
- **Breakage:** `agy` with Neon (`gemini-4-neon-high`), from a copy outside the worktree with writes, shell commands and web search denied, conversation `bf6dab8b-d25b-4344-b6c6-1332b70b3e21`. The copy was unchanged afterwards. Triaged by a Claude Code subagent on Fable 5.2.

Both reviewers found that each of the 30 open questions has exactly one owner, and that no whole ticket is unnecessary. The full reviews and triages are under `ai_tmp/client-spec-review/34-39/`, which is not tracked.

| # | Finding | Verdict | Resolution |
| --- | --- | --- | --- |
| Astra 1, Neon 3 | Ticket 39 can finish while approval is pending | Valid in part | The box stays open until approval, and planning stays blocked until the merge |
| Neon 3 | Ticket 34 passes with everything "Not measured" | Valid | Measurements 1 to 3 need a result on both platforms, or the agent stops and asks |
| Astra 2, Neon 6 | Open question 32 has no behaviour to accept | Valid (Neon's triage); valid in part (Astra's) | Ticket 36 decides it |
| Neon 6 | Open question 35 is accepted too early, and contradicts the sketch | Valid on timing; invalid on the contradiction | Ticket 35 owns it, after how a task gets its location |
| Astra 3, Neon 10 | A key path would pull in ticket 37's questions and downstream design | Valid; valid in part | Limited to items 1 to 5 of research 30's list |
| Neon 10 | Ticket 36 needs two key moments | Invalid: tickets 20 and 26 ran one | None |
| Astra 4 | "The host keeps each key to one process" is an inference | Valid in part | Replaced with what the maintainer said |
| Astra 5 | Reusing research conflicts with `AGENTS.md` and the handbook | Invalid: these tickets cite files already checked | None |
| Neon 1 | Ticket 34 measures before the application's facts are known | Valid | Ticket 34 asks four facts first |
| Neon 1 | Open questions 16, 21 and 30 should follow ticket 35 | Invalid for 16 and 30; valid in part for 21 | Question 21 is put with a measure that needs no engine, and ticket 35 checks ticket 36's answers |
| Neon 2 | Tickets 35 and 37 overlap on pushes at shutdown and of leftovers | Valid in part | Ticket 35 says which process may push; ticket 37 writes the push rules |
| Neon 4 | Ticket 39's review timing, stale facts and missing pages | Valid in part | Changes at approval are reviewed; true statements stay; decision 0007 is added |
| Neon 4 | `AGENTS.md` does not permit ticket 39's other edits | Invalid | None |
| Neon 5 | "Python hosts only" conflicts with decision 0003 | Valid in part: no conflict | Ticket 36 says what the choice means |
| Neon 5 | How the Rust core reaches Python's logging is undecided | Out of scope: build detail | None |
| Neon 7 | Undecided: what a stored row survives, unreadable leftovers, a killed run's last position, how a write names its table, how the host names the receiver | Valid or valid in part | Added to tickets 35, 36 and 37 |
| Neon 7 | Undecided: what is persisted, counting of removed leftovers, the rest of the Python surface, where settings live | Out of scope or invalid: private, already asked, or build detail | None |
| Neon 8 | Gaps in what ticket 34 measures | Valid or valid in part for three; invalid or out of scope for the rest | Added SQLite beside Python's `sqlite3`, deletion in a live store, and the container's architecture |
| Neon 9 | Ticket 37 has a dead end and a narrow criterion | Valid in part | Both reworded |
| Neon 11 | Ticket 38's trace assumes one layout and omits a killed parent | Valid in part; valid | Both fixed, and the register's Product entries are left to ticket 39 |
| Neon 12 | What happens if a reviewer cannot run; "two exceptions" names different tickets | Valid | The usual fallback applies and the box stays unticked; heading changed |
| Neon 12 | Ticket 38's reading list, and preconditions on tickets 35 to 39 | Invalid | None |
| Neon B | Drop the two-DuckDB test, the build-time limit, three accepted questions and ticket 38's full table | Out of scope or invalid: the maintainer asked for the test and the full check | None |

## Round 2, 2026-12-07

Round 2 read tickets 34 to 42 and `STORAGE-MEASUREMENTS.md` at `f0965e8`, under their present numbers.

- **Conformance:** Codex with Astra (`gpt-6-astra`, high effort), read-only, session `01a2537b-0cc2-7d03-bdd8-3d9191952ed1`.
- **Breakage:** `agy` with Neon (`gemini-4-neon-high`), fenced as in round 1, conversation `1f49eeac-f299-48fa-803b-1afa6b3b4884`. The copy was unchanged afterwards.

One Claude Code subagent on Fable 5.2 triaged both. Both reviewers again found that every open question has one owner. `REVIEW.md` allows two rounds, so no reviewer has read this round's fixes. No candidate has been built or timed.

| # | Finding | Verdict | Resolution |
| --- | --- | --- | --- |
| Astra 1, Neon 1 | Four tickets would make different rows, calls into Rust and controls | Valid | The protocol carries one row script with its output's hash, one call path, and controls in plain Python |
| Astra 2, Neon 3 | Ticket 39 reruns measurements outside the rule for the code | Valid; Neon's wider rule refused | The ticket that owns a measurement runs it again |
| Neon 2, B | The runs could take many hours, and what varies is not stated | Valid | Each measurement states its sizes, durability and repeats, with a ten-minute stop |
| Neon 2 | Cap DuckDB at 128 MiB | Invalid: an invented value | None |
| Neon 3 | The timing lock allows builds during timings, and a dead session blocks everyone | Valid | The lock covers builds, sits on the Mac only and names its owner |
| Neon 4, A | "Two processes on one store" is unclear, and nothing reads a store being written | Valid; valid in part | A second process tries to write, then to read; a reader thread inside the writer is left out |
| Neon 5, 6 | Import time, units, pace and removal are not fixed | Valid | Fixed in the protocol; a second way of counting bytes is left out |
| Neon 7, A | Under a shared owner, runs, declarations and the socket test are unclear | Valid in part | Ticket 39 asks both, and ticket 36 uses a plain blocking send |
| Neon 8 | The SQLite lock test and the killed-task test can pass falsely | Valid | A separate process probes the lock, and kills fall inside the write |
| Neon 9, B | The container is not pinned, and x86_64 emulation adds little | Valid or valid in part | Image digest and Rust version recorded; emulation dropped |
| Neon 9 | Ticket 34 needs the application's DuckDB version first | Valid | It is now a precondition |
| Neon 10, A | The results table is loose, and keyed state is not measured | Valid in part; valid | Table fixed by a rule; ticket 39 says what was not measured |
| Astra B | Which thread pushes, and exact retry timing, can wait | Valid in part | None: the maintainer can leave them to the build when asked |

## Tickets 44 and 45, 2026-12-09

Both rounds read the uncommitted drafts of tickets 44 and 45 on `fc6c47b`, with the edits to `CONTEXT.md`, `REVIEW.md` and tickets 41 and 42. Each reviewer ran on a copy outside the worktree, and every copy was unchanged afterwards. Both were told to use no network. The `agy` settings did not deny its web search, and its output records no tool calls.

- **Conformance:** Codex with Astra (`gpt-6-astra`, high effort), read-only. Round 1 session `01a25cb8-c720-7af2-b9e6-830ad22671ef`, round 2 session `01a25cc2-a90d-7311-823f-26569c6bd398`.
- **Breakage:** `agy` with Neon (`gemini-4-neon-high`), fenced in default mode with writes denied. Round 1 conversation `90286bac-003b-4dfe-b701-62358c002616`, round 2 conversation `b3925c62-1fa1-4452-924c-5bf036327a39`.
- **Triage:** two Claude Code subagents on Opus 5.5, one for each lens, each resumed for round 2. The coordinating agent merged their fixes where they touched the same passage. The full reviews and triages are under `ai_tmp/client-spec-review/44-45/`, which is not tracked.

| Round | # | Finding | Verdict | Resolution |
| --- | --- | --- | --- | --- |
| 1 | Astra 1, Neon 9 | The `_transect_` names, `POST` and the 200 status were answered in ticket 40, and the drafts put them again | Valid in part | Kept as options, because the plan the maintainer approved lists them. Both tickets now flag each one and cite that plan |
| 1 | Neon 1 | Normalised rows for `definition` would move ticket 43's answered placement of the component | Valid in part | Kept as an option, flagged as the third answered point |
| 1 | Astra 2, Neon 8 | `CONTEXT.md` lets no ticket edit it, yet ticket 45 adds a note | Valid in part | Ticket 45 cites the approved plan, which asks for the note. Asked after the review, the maintainer chose that ticket 45 also updates ticket 41's Status |
| 1 | Astra 3, Neon 5 | `REVIEW.md` gives ticket 42's record as the hand-backs of 38 to 41 only | Valid | Now 38 to 41, 43 and 45 |
| 1 | Neon 2 | Ticket 45 asks reviewers to run the union example, and nothing unrun reaches ticket 42 | Valid | The example is written from ticket 44's sources, covers all three changes, and what nobody ran goes to a list for ticket 42 |
| 1 | Neon 3 | Ticket 44 judges the request against Iceberg, and no criterion covers question 5 or the keyed slot | Valid | Question 5 is judged against RFC 9110, the comparables and ticket 40; two criteria added |
| 1 | Neon 4 | Ticket 45's table drops constraints, the keyed slot and the request, and one criterion passes vacuously | Valid | All three added, the worked example gains the push, and the criterion is no longer conditional |
| 1 | Neon 6 | "Optional" question 4, and no answer for a repeat whose bytes differ | Valid | "Optional" removed; a later dialog asks what the receiver answers |
| 1 | Neon 7 | The schema `transect` is not unioned, and `_transect_attribution` is not put | Valid in part | The union of the schema `transect` is added. The other Derived columns were put to the maintainer, below |
| 1 | Neon 10 | Ticket 44 omits "Research files" | Valid | Added to its reading, research file and criteria |
| 1 | Neon S3 | The bundled build may lack `JSON` or `VARIANT` | Valid | Ticket 44 asks which build feature or extension each option needs |
| 1 | Other suspicions | The quotation may not be verbatim; ticket 43 may not be merged; external claims are unchecked | Invalid or out of scope | None |
| 2 | Astra | No finding | | None |
| 2 | Triage | Ticket 40's test receiver fails a repeat whose rows differ, which neither ticket names | Valid | Named in ticket 44's question 5 and ticket 45's question 4 |
| 2 | Neon 1 | Ticket 45's first key moment comes before the table exists | Valid | It now comes once the table, the request and the examples are drafted |
| 2 | Neon 2, 3 | `appender-arrow` misnamed, and the build features are lost on the way to ticket 42 | Valid | Both crates and research 27's optional parts named; ticket 45 carries the release, features and extensions to ticket 42 |
| 2 | Neon 4 | The Excludes and `FailPush` can go stale | Valid | Ticket 45 names both, and its criterion matches |
| 2 | Neon 5 | `VARIANT` for `definition` is not flagged against ticket 43's answer | Valid in part | Both tickets flag a type other than JSON text |
| 2 | Suspicions | Five suspicions, two from Astra and three from Neon | Out of scope or invalid | None |

After the review, the maintainer was asked whether ticket 45 should also put `_transect_attribution` and the layout's other Derived columns, since ticket 41 checks only the specification and the layout lives outside it. They chose "Yes, in ticket 45", and tickets 44 and 45 now name `_transect_attribution`, `_transect_position`, `layout_version`, `file_number` and `pid`. Asked whether ticket 45 or the maintainer should settle ticket 41's Status, they chose "Ticket 45 updates it". `REVIEW.md` allows two rounds, so no reviewer has read the round 2 fixes.
