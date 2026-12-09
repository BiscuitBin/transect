# 45: Decide the file layout's types and constraints

**Status:** blocked: waits for ticket 44

**Blocked by:** ticket 44, which researches the options. Ticket 41 waits for this ticket.

**Recommended agent:** Claude Code, Opus 5.5 (`claude-opus-5-5`), high effort. It needs `AskUserQuestion`.

**What to build:** The maintainer chooses the types and constraints of layout version 1 of the pushed DuckDB file, and the method and status code of a push. The ticket brings tickets 40, 43 and 45 together in one table of the layout, ready for ticket 42.

**Why it exists:** Most of layout version 1 is "Derived": an agent filled it in and the maintainer never chose it. On 2026-12-09 the maintainer asked for it to be reviewed against appending the tables to Iceberg or DuckLake and unioning them across files over time. Their request is quoted in full in ticket 44. Ticket 44 researches the options. This ticket puts them to the maintainer.

**Already decided. Do not ask these again:**

- **The endpoint is idempotent.** Ticket 40's "Whole file" answer: the receiver recognises a repeat by run id and file number, stores nothing and confirms again.
- **Columns carry no ids** (ticket 20).
- **A declared table version or definition hash** is open question 13, deferred until after the MVP (ticket 38).
- **A push sends the whole DuckDB file, and DuckDB is the local store** (tickets 39 and 40).
- **The collector's internals are out of scope.** Iceberg and DuckLake come in only as places the rows must be able to go.

Three points were part of an answer, and are put again only because the maintainer asked on 2026-12-09. Their request asks about `PUT` itself. The plan the maintainer approved on 2026-12-09 for tickets 44 and 45 adds the rest: flat `_transect_tenant_<level>` columns and normalised rows among the options, and "Also 200 against 201, and whether a repeat should compare bytes". The names of the `_transect_` fields are not Derived (ticket 40), so an option with flat `_transect_tenant_<level>` columns says that it changes an answered name. `POST` was in the preview of the chosen "Whole DuckDB file" option, and the 200 status in that of the chosen "Whole file" option (ticket 40), and the question on the request says so. The component is kept in the `definition` JSON of `transect.tables` (ticket 43, "In transect.tables JSON"), so an option of normalised rows says where the component goes and that it moves an answered placement, and an option of another type than JSON text, such as `VARIANT`, says that the answer named the JSON.

**Read first:**

- `CONTEXT.md`, "The pre-MVP tickets", and above all "How tickets 38 to 41, 43 and 45 put a question".
- Ticket 44's hand-back and `research/44-the-file-layouts-types-and-constraints.md`.
- Ticket 40's hand-back: "What is pushed", "Confirmation and repeats", the test receiver and the worked example.
- Ticket 43's hand-back: "The layout in the file, as ticket 43 adds to it", the test receiver and the worked example.

**What to put to the maintainer, in this order.** Each question recommends one option, with its reason, and shows in a preview the layout text that option leaves:

1. **Types.** The type of `transect.tables.definition`, or whether it becomes rows of a table of its own; of `_transect_tenant`; of the run ids (`transect.file.run_id`, `transect.producers.run_id`, `transect.producers.parent_run_id` and `_transect_run_id`); of `_transect_observed_time` and the declared `timestamp` type; how the declared `json` type is stored; and the types of the other columns (`_transect_attribution`, `_transect_position`, `layout_version`, `file_number` and `pid`), which the maintainer added on 2026-12-09. A choice that depends on another goes in a later dialog.
2. **Constraints.** Which of a primary key, a foreign key, `UNIQUE`, `NOT NULL`, `CHECK` and an index the file has. Start from the maintainer's leaning, verbatim: "should we or should we not have foreign keys, indexes, primary keys, or any other such constraints? I would lean towards no." Say how a keyed state table then keeps one row for each slot.
3. **The request.** `PUT` or `POST`, and the status code for a first store and for a repeat.
4. **A repeat's bytes.** Whether a receiver compares a repeat's bytes with the file it already has. Today that is Derived: it does not, so a repeat whose bytes differ is confirmed too. The test receiver records a repeat whose rows differ as a test failure, which is also Derived (ticket 40, "The test receiver"); the answer says whether that changes. If it should compare them, a later dialog asks what the receiver answers when they differ, and so which of ticket 40's three outcomes the client sees.

**Check each option against these:**

- The rows can be appended to Iceberg and to DuckLake without a lossy step that ticket 44 names.
- Files from different runs, with a column added, an optional column left out or tenant levels changed, can be unioned, the tables of the schema `transect` among them.
- The bundled DuckDB supports the option, from the release and with the features and extensions ticket 44 names.
- A write never fails and never blocks, and a constraint never makes a stored batch fail for a reason the maintainer did not choose.

**What the hand-back must hold:**

- Each question and the maintainer's answer, verbatim and dated, before the first review.
- A replacement table for layout version 1: every table and column, with its type, whether it may be NULL, any constraint, and which of tickets 40, 43 and 45 set it, ready for ticket 42. It says how a keyed state table keeps one row for each slot, and marks "Derived" whatever the maintainer did not choose. It names each passage of the hand-backs of tickets 40 and 43 that it replaces, including the list of what makes producer data broken and the test receiver's checks, wherever a choice changes them. This ticket does not edit tickets 40 or 43.
- The request as chosen: the method, the path, the headers, and the status code and body for a first store and a repeat, and for a repeat whose bytes differ if they are compared. It names each passage of ticket 40's "What is pushed" and "Confirmation and repeats" that it replaces.
- A worked example: ticket 43's file in the chosen types, and ticket 40's push and its repeat with the chosen method and status codes.
- A union example: one table from two files, read together, for a column added, an optional column left out and tenant levels changed. It is written from ticket 44's sources and not run: this ticket runs no code.
- For ticket 42: the oldest bundled DuckDB release the choices need, and any feature of the `duckdb` crate or `libduckdb-sys` or DuckDB extension they add, saying that ticket 34 measured a build without them. Then what the build must check in the bundled DuckDB because nobody ran it, such as the union example and each chosen type, as ticket 40's hand-back lists its own.
- Specification edits only where a rule changes, made with the `tend` skill. Most of the layout and the HTTP request are excluded from the specification. `VersionedFileLayout`, the Excludes and every comment that points to the hand-back of ticket 40 or of ticket 43 for the layout or the request, such as `FailPush` and `ThreeOutcomes`, also name this ticket. What the Excludes say the layout holds, such as "the definition JSON's component key", matches the chosen layout. A Derived statement that a choice bears on, such as `ThreeOutcomes`'s "without comparing bytes", the ordinary failures `FailPush` and `ThreeOutcomes` list, and `size_of`'s "the same compact text is stored", is changed to match the answer or keeps its marker.
- `CONTEXT.md` gains "What ticket 45 decided", and ticket 41's Status says it is ready once this ticket is merged. "How to work a ticket" there lets no ticket edit another file, but the plan the maintainer approved on 2026-12-09 for tickets 44 and 45 asks for the note, and the maintainer chose the Status change on 2026-12-09.

**Out of scope:** anything listed above as already decided; the collector's internals; how rows are moved into Iceberg or DuckLake; encryption and sign-in; code. This ticket writes no decision record: ticket 42 does.

**Adversarial review:** Follow `REVIEW.md` at two key moments: once the answers are recorded and the replacement table, the request and the examples are drafted from them, before the specification changes, and before hand-back. At each, request both reviews: conformance from Codex with Astra (`gpt-6-astra`, high effort), and breakage from Antigravity (`agy`) with Neon (`gemini-4-neon-high`), fenced. Triage with separate subagents. Questions to put to them:

1. Does every type and constraint in the table match a recorded answer, or carry a "Derived" marker?
2. Does the union example follow from the DuckDB sources ticket 44 cites, for a column added, an optional column left out and tenant levels changed, and is every point nobody ran listed for ticket 42?
3. Can a chosen constraint make a stored batch fail, or lose a row uncounted?
4. Could someone build the client and the receiver apart, from the hand-back alone, and have them work together?
5. Does anything reopen a question listed above as already decided?

**Acceptance criteria:**

- [ ] Every question above is answered by the maintainer, or left open with the maintainer's agreement, verbatim in the hand-back, and each option that changes one of the three answered points said so
- [ ] The hand-back has the replacement table with constraints and the keyed slot, the request as chosen, each naming the passages of tickets 40 and 43 it replaces, a worked example with the push, a union example for all three changes, and for ticket 42 the release, features and extensions the choices need and the list of what nobody ran
- [ ] The specification holds every rule a choice changes, every comment that points to ticket 40 or ticket 43 for the layout or the request also names this ticket, the Excludes, `FailPush`, `ThreeOutcomes` and `size_of` agree with the answers, and `just check-specs` and `just analyse-specs` are clean
- [ ] `CONTEXT.md` has "What ticket 45 decided", ticket 41's Status says it is ready once this ticket is merged, and `just check` ends green
- [ ] Astra and Neon both reviewed at each key moment, separate subagents triaged, and the hand-back lists every finding with its verdict, resolution and model
- [ ] No code and no dependency is added, and no decision record is written
