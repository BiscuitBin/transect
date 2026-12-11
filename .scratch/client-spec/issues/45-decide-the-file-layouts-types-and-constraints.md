# 45: Decide the file layout's types and constraints

**Status:** handed back on 2026-12-11 (UTC): the maintainer's answers recorded and carried into the specification, reviewed in two rounds at each of two key moments, no code in the repository; not pushed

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

- [x] Every question above is answered by the maintainer, or left open with the maintainer's agreement, verbatim in the hand-back, and each option that changes one of the three answered points said so (the record cannot show it for "Normalised rows", which was not chosen: see "Points to know")
- [x] The hand-back has the replacement table with constraints and the keyed slot, the request as chosen, each naming the passages of tickets 40 and 43 it replaces, a worked example with the push, a union example for all three changes, and for ticket 42 the release, features and extensions the choices need and the list of what nobody ran
- [x] The specification holds every rule a choice changes, every comment that points to ticket 40 or ticket 43 for the layout or the request also names this ticket, the Excludes, `FailPush`, `ThreeOutcomes` and `size_of` agree with the answers, and `just check-specs` and `just analyse-specs` are clean
- [x] `CONTEXT.md` has "What ticket 45 decided", ticket 41's Status says it is ready once this ticket is merged, and `just check` ends green
- [x] Astra and Neon both reviewed at each key moment, separate subagents triaged, and the hand-back lists every finding with its verdict, resolution and model
- [x] No code and no dependency is added, and no decision record is written

## Hand-back

### The questions and the maintainer's answers, verbatim

The dialogs were answered on 2026-12-09 and 2026-12-10, local time (US Pacific); the headings give UTC. "(Recommended)" is part of the label the maintainer was shown. The dialog tool in this session gives an option a label and a description and has no preview field, so each option's preview, the layout text it leaves, was put at the start of its description, after "Leaves:". Where a record gives an option by its label alone, its description was not recorded and cannot be recovered now, and the Run ids, Attribution, Integers, Tenant and Timestamps records name no other option at all. So the record shows a change notice only in a chosen option's description, and in the request question's own text, which says that POST and 200 were in ticket 40's chosen previews and so covers "PUT, 200 always" too. Whether "Normalised rows" said that it moves ticket 43's answered placement of the component is not recorded. It was not chosen, so its notice, present or not, changed no answer.

#### Dialog answered 2026-12-10 07:44 UTC

**Definition.** Ticket 45, question 1 (types). In each pushed file, transect.tables has one row for each table, and its `definition` column holds that table's declaration as JSON text in a VARCHAR (today, Derived): kind, tenant levels, columns, key and component. You asked whether it should be a VARIANT. Which type should it be? It is a few rows a file, read when a file is ingested. This is part of the file's contract, so it is needed before MVP planning; left open, VARCHAR stays, marked Derived.

- Answer: "VARIANT"
- The option's description: Leaves: `definition VARIANT`, binary, with its keys sorted. Changes ticket 43's answer, which named JSON text. Costs: Iceberg v2 refuses VARIANT; v3 and DuckLake take it. The measured write path stores JSON text as one VARIANT string, not an object, so a real object needs SQL and the json extension. The Rust crate cannot read VARIANT back. Its compression starts only at 30,000 rows, far above this table's size.
- The other options shown: "JSON text in VARCHAR (Recommended)", "DuckDB's JSON type" and "Normalised rows".

**Run ids.** Ticket 45, question 2 (types). Four columns hold a run id, which is the run's UUIDv7 as lower-case text with hyphens: transect.file.run_id, transect.producers.run_id and parent_run_id, and each data row's _transect_run_id. Today they are VARCHAR (Derived). Should they use DuckDB's UUID type? Iceberg and DuckLake cannot change a column between string and uuid later without rewriting its files, so this is hard to undo once data is collected. Needed before MVP planning; left open, VARCHAR stays, marked Derived.

- Answer: "UUID (Recommended)"
- The option's description: Leaves: run_id, parent_run_id and _transect_run_id as UUID (16 bytes). The request path and the JSON answers keep the text form. Why: by your answers every value is already a UUID, Iceberg v2 and v3 and DuckLake store it as uuid with nothing lost, and the measured write path takes it (the Rust crate tests this). DuckDB's guide measured joins about 1.9x faster than on text, on a large benchmark, not at our size. Cost: the columns can only hold UUIDs, and readers get a UUID value rather than a string.

**Attribution.** Ticket 45, question 3 (types). Every data row's _transect_attribution holds one of three words: attributed, unattributed or untenanted. Today it is VARCHAR (Derived). Should it be an ENUM of those three words? Needed before MVP planning; left open, VARCHAR stays, marked Derived.

- Answer: "VARCHAR (Recommended)"
- The option's description: Leaves: `_transect_attribution VARCHAR`, one of the three words. Why: Iceberg and DuckLake both take it as a string with nothing lost, a fourth word later needs no schema change anywhere, and DuckDB already compresses so few distinct values on disk. Cost: DuckDB itself does not refuse a fourth word; the client writes only the three.

**Integers.** Ticket 45, question 4 (types). Four columns hold whole numbers that are always 1 or more: _transect_position (BIGINT), transect.file.layout_version (INTEGER), transect.file.file_number (BIGINT) and transect.producers.pid (BIGINT, may be NULL), all Derived. Should they stay signed, or become unsigned types, which refuse negative numbers? Needed before MVP planning; left open, today's types stay, marked Derived.

- Answer: "Signed, as today (Recommended)"
- The option's description: Leaves: `_transect_position BIGINT`, `layout_version INTEGER`, `file_number BIGINT`, `pid BIGINT`. Why: Iceberg has only signed integers, so these become int and long in Iceberg v2 and v3, and int32 and int64 in DuckLake, with nothing lost; both can widen INTEGER to BIGINT later in place. Cost: DuckDB does not refuse a negative number; the client never writes one.

#### Dialog answered 2026-12-11 03:35 UTC

**Tenant.** Ticket 45, question 5 (types). On a tenant-scoped data table, _transect_tenant holds the row's tenant path: today a STRUCT with one VARCHAR field for each declared level, in order, NULL when unattributed (Derived; its name was your answer in ticket 40). You asked whether it should be a VARIANT. A table's levels can change between runs, like a column added. Astra (Codex) and Neon (agy), asked neutrally, both advise flat columns, and both name today's STRUCT as the best alternative. Needed before MVP planning; left open, STRUCT stays, marked Derived.

- Answer: "Flat level columns (Recommended)"
- The option's description: Leaves: `_transect_tenant_<level> VARCHAR`, one for each declared level (such as `_transect_tenant_org`), all NULL when unattributed, none on a tenant-free table; the level order stays in the definition's tenant_levels. Changes ticket 40's answered name `_transect_tenant`. Why: each level keeps its own statistics, and Iceberg and DuckLake can partition and sort on it directly. A level added, removed or renamed between files unions like any column, padded with NULL. The measured path writes it as is. Costs: no one column holds the whole tenant, and a new level is an ADD COLUMN downstream. A level name over 46 characters exceeds PostgreSQL's 63-byte limit, which a PostgreSQL-backed DuckLake might hit (inferred, not checked).

**Timestamps.** Ticket 45, question 6 (types). Every data row's _transect_observed_time, and any column declared as timestamp, holds an instant: microseconds since 1970 in UTC. Today both are TIMESTAMP, DuckDB's type without a time zone (Derived). Should they be TIMESTAMPTZ? In Iceberg and Parquet a plain timestamp means a local wall-clock time, not an instant, and Iceberg cannot change a column from timestamp to timestamptz later. Astra and Neon, asked neutrally, both advise TIMESTAMPTZ for both, and name TIMESTAMP for both as the best alternative. Needed before MVP planning; left open, TIMESTAMP stays, marked Derived.

- Answer: "TIMESTAMPTZ for both (Recommended)"
- The option's description: Leaves: `_transect_observed_time TIMESTAMPTZ`, and timestamp as TIMESTAMPTZ, in microseconds: the same stored number as today. Why: Iceberg v2 and v3, Parquet and DuckLake all read it as an instant in UTC, as their specifications state, with nothing lost, and can partition it by hour or day. Costs: a reader shows the values in its own time zone. Whether the bundled build without DuckDB's time-zone extension (icu) creates and writes it with no download was not run: ticket 42 must check it, or add that extension.

**Declared json.** Ticket 45, question 7 (types). A column declared as json holds any JSON value. Today it is VARCHAR holding the value's compact text (Derived), and the row-size rule says the same compact text is stored. You chose VARIANT for transect.tables.definition. Should declared json columns be VARIANT too, or another type? Unlike definition, these are data rows, written in bulk by the measured write path. Needed before MVP planning; left open, VARCHAR stays, marked Derived.

- Answer, typed in place of an option: "I'm leaning towards option 2, but can you expand on the following and better explain it (also expand on it): "the measured bulk write path cannot write a JSON value as a VARIANT object, so each would go through SQL with the json extension""
- The options shown: "Compact text in VARCHAR (Recommended)"; "VARIANT, like definition", whose description was: Leaves: json as VARIANT, its keys sorted; the compact text is not kept, so the row-size rule's "the same compact text is stored" no longer holds. Gains: Iceberg v3 and DuckLake compress it and keep statistics inside it. Costs: the measured bulk write path cannot write a JSON value as a VARIANT object, so each would go through SQL with the json extension, a slower path that was not measured. Iceberg v2 refuses it. Compression starts only at 30,000 rows in a group, not known for our tables; and "DuckDB's JSON type".
- The explanation the maintainer asked for, and the question put again, are in the next dialog.

#### Dialog answered 2026-12-11 03:40 UTC

**Declared json**, put again with the explanation the maintainer asked for. Ticket 45, question 7 again, with the explanation you asked for. How rows reach the file today: the client hands each batch to DuckDB's appender as Arrow columns, the path research 34 measured. The Rust crate has no Arrow form for VARIANT, so a json value arrives as text, and DuckDB's appender stores text put into a VARIANT column as one VARIANT string, such as "{\"a\":1}", not as an object with a key a: nothing inside it can be queried or compressed. An Arrow struct does become an object, but a struct column has the same fields in every row, and json values differ from row to row. The way the research found: append the batch's text to a staging table as today, then in the same transaction run one INSERT ... SELECT that casts the text to JSON and then to VARIANT, so DuckDB parses it. That cast is DuckDB's json extension, which the build must compile in (Cargo feature json), or DuckDB tries to download it while storing. A C API that skips the staging table needs unsafe code, which this repository forbids, until the Rust crate wraps it. Which type should declared json columns have? Needed before MVP planning; left open, VARCHAR stays, marked Derived.

- Answer, typed in place of an option: "introduced official support for the Parquet VARIANT type in version 57.0.0, https://arrow.apache.org/blog/2025/10/30/arrow-rs-57.0.0/. Does this change your opinion."
- The options shown: "Compact text in VARCHAR (Recommended)", whose description was: Leaves: json as VARCHAR holding the compact JSON text, the text the row size counts. Why: it stays on the measured path, needs no extra build feature, adds no new way for a batch to fail, and Iceberg v2 and v3 and DuckLake take it as a string. Costs: a query inside it parses the text every time, and nothing is compressed by field. A later layout could move to VARIANT, but a union of old and new files then turns the old text into VARIANT strings unless the reader casts it as JSON first. And "VARIANT, through SQL", whose description was: Leaves: json as VARIANT, keys sorted. The row size still counts the compact text, but that text is not what is stored. Gains: once compressed (in DuckDB from 30,000 rows in a group, not known for our tables; also in Iceberg v3 and DuckLake), a query on a field inside skips files by statistics and parses nothing. Costs: the build adds the json extension. Each batch takes the staging step, whose speed was not measured; it runs on Transect's own thread, so writes still never block, but a slower store fills the queue sooner in a burst. If DuckDB's parser refuses a value the client accepted (not checked), that batch fails and its rows are counted lost. Iceberg v2 refuses VARIANT.
- The explanation shown in the session before this dialog repeated the question's account of the write path, from research 44 (Q1.17, Q3.19, B2, B3 and Q4.29).
- This session has no web access, so the link was put to Astra and Neon, who may read the web read-only, before the question was put again.

Before the next dialog, Astra and Neon read the link and the sources it leads to, read-only, from a neutral prompt (`ai_tmp/client-spec/45/advice2-task.md`, not committed). Both found that the link does not change the cost for the MVP, and both advised compact text. They differed on one point: Astra read duckdb-rs's dependency on Arrow 60 as a version mismatch with arrow-rs 57's Variant crates, and Neon as no blocker in itself. Astra corrected the account given in the last dialog: Arrow can hold JSON values that differ row by row, so the staging-table cast is the cheapest route in this build, not the only one.

#### Dialog answered 2026-12-11 04:14 UTC

**Declared json**, put a third time. Ticket 45, question 7, put a third time with your link checked. This session has no web access, so Astra and Neon read the arrow-rs 57.0.0 post and the sources. Both found that arrow-rs 57 adds experimental Parquet Variant support, in separate parquet-variant crates; in Arrow a Variant column is the extension type arrow.parquet.variant, stored as a struct of binary metadata and value. duckdb-rs v1.20001.0, the Rust crate the client writes through (on Arrow 60), recognises only the UUID extension. Its appender would therefore pass that column as STRUCT(metadata BLOB, value BLOB), and DuckDB would silently store an object holding those two blobs, not your JSON value (traced in source, not run). DuckDB itself decodes Arrow Variant, but only through C functions duckdb-rs does not wrap, which would need unsafe code. A Parquet route, writing a temporary file each batch and reading it back, needs the parquet build feature and the parquet-variant crates, so a decision record. Both advise compact text for the MVP; it would change once duckdb-rs decodes Arrow Variant on append. Astra corrects the last question: Arrow can hold differing JSON values row by row; the staging-table cast is the cheapest route here, not the only one. Which type should declared json columns have? Needed before MVP planning; left open, VARCHAR stays, marked Derived.

- Answer, typed in place of an option: "I want you to spin up an `agy` remote agent to test / verify your claims and perform some rough timing tests / comparisons on the writer side. This is about your claims about the write side components (e.g. duckdb, arrow, and the needed extensions for both VARIANT and JSON). "
- The options shown: "Compact text in VARCHAR (Recommended)" and "VARIANT, through SQL", each with the description of the last dialog, except that the first now ended: "A later layout version can move to VARIANT once duckdb-rs decodes Arrow Variant; a union of old and new files then needs the old text cast as JSON first, or it becomes VARIANT strings."

**Constraints.** Ticket 45, question 8 (constraints). Today the file declares no SQL constraint or index; the layout states its rules in words (Derived). You wrote: "should we or should we not have foreign keys, indexes, primary keys, or any other such constraints? I would lean towards no." DuckDB checks every constraint as a batch is stored, and one violation fails the whole batch. Iceberg and DuckLake keep only NOT NULL; they refuse the rest when a table is created or copied from the file, and drop them on an insert. A keyed state table must still hold one row for each slot. Which should the file have? Needed before MVP planning; left open, none stays, marked Derived.

- Answer: "None (Recommended)"
- The option's description: Leaves: no primary key, foreign key, UNIQUE, NOT NULL, CHECK or index in the file. "Never NULL", "one row for each slot" and "_transect_run_id names a producer row" stay written rules; a receiver that finds one broken answers 500, as you chose in ticket 43. A keyed slot: in the transaction that stores a batch, the client keeps each slot's highest position and replaces the slot's older row (delete and insert, or MERGE INTO, matching attribution, tenant levels and key, NULLs included; left to the build, not run). Why: nothing in the file can fail a batch, Iceberg and DuckLake take every table as it is, and it matches your leaning. Cost: DuckDB itself does not catch a client bug.
- The other options shown: "NOT NULL on own columns", "Also on required columns" and "Keys and indexes too".

**Request.** Ticket 45, question 9 (the request). Today a push is POST <endpoint>/v1/runs/<run id>/files/<n>, and the receiver answers 200 with the confirmation JSON for a first store and for a repeat; the client confirms only on 200. POST was in the preview of your "Whole DuckDB file" answer and 200 in that of your "Whole file" answer (ticket 40), which still marks the request Derived; you asked whether it should be PUT. The endpoint is idempotent already: a repeat stores nothing and is confirmed again. RFC 9110 fits PUT to a URI the client names, as here, and gives it the meaning "create or replace"; for a PUT that creates, it requires 201, and for a repeat 200. Which method and status codes? Needed before MVP planning; left open, POST and 200 stay, marked Derived.

- Answer: "PUT, 201 then 200 (Recommended)"
- The option's description: Leaves: PUT <endpoint>/v1/runs/<run id>/files/<n>; a first store answers 201 Created and a repeat 200 OK, each with {"confirmed": true, "run_id": ..., "file": n}; the client confirms on either. Changes POST and 200 from ticket 40's previews. Why: the client names the URI and sends the whole file, which is PUT's case in RFC 9110; PUT tells proxies and HTTP libraries that a push is safe to repeat; and 201 against 200 shows in logs and tests whether a push was new. Cost: PUT means create or replace, and a repeat here replaces nothing; RFC 9110 leaves how the server stores it to the server.
- The other options shown: "POST, 200 always (today)" and "PUT, 200 always".

**Repeat bytes.** Ticket 45, question 10 (a repeat's bytes). After a lost confirmation the file is pushed again, and the receiver recognises the repeat by run id and file number, stores nothing and confirms again: that is settled. Today it does not compare the repeat's bytes with the file it has (Derived), so a repeat whose bytes differ is confirmed too, and ticket 40's test receiver fails a test only when a repeat's rows differ (Derived). A correct client never sends different bytes for one file, since a closed file is never written again. Comparing would catch a client bug that reused a run id and file number. It needs the receiver to keep a 32-byte SHA-256 for each file, and relies on reading a closed file never changing it, which DuckDB's source shows but nobody has run. Should a receiver compare? If yes, the next dialog asks what it answers when they differ. Needed before MVP planning; left open, no comparison stays, marked Derived.

- Answer, typed in place of an option: "I'm leaning towards option three because I think that this is an important and arguably cheap sanity check. It's also the case that by the time the client is uploading the file, it shouldn't change if it's uploaded multiple times, for instance. And we can also mitigate it by having the receiver or collector only storing the most recent hashes, a bounded set. perform some quick research / tests to sanity check this idea and it's claims. As well as check pior-art"
- The options shown: "No; tests compare bytes (Recommended)", "No; tests compare rows (today)", and "Yes, receivers compare", whose description was: Leaves: a receiver keeps a SHA-256 of each stored file and compares a repeat's; equal, it confirms again; different, it gives the answer you choose next. Costs: 32 bytes kept for each file, a hash of every body, and a rule that relies on a closed file's bytes never changing when it is read (shown in DuckDB's source, not run).

Before the next dialog, at the maintainer's request in the last one ("spin up an `agy` remote agent to test / verify your claims and perform some rough timing tests"; "perform some quick research / tests to sanity check this idea and it's claims. As well as check pior-art"), one remote Antigravity session (Gemini 4 Neon, xhigh) built bundled DuckDB v2.0.1 through duckdb-rs 1.20001.0 three ways, ran the write-side checks and timings, and read the prior art on bounded repeat checks, read-only. Its code was throwaway, outside the repository, and is not committed; its findings are in this ticket's research file.

#### Dialog answered 2026-12-11 07:25 UTC

**Declared json**, put a fourth time. Ticket 45, question 7, put a fourth time, with the results of the remote run you asked for. It ran Gemini 4 Neon xhigh in a remote agy workspace, with bundled DuckDB v2.0.1 through duckdb-rs 1.20001.0 on a 2-vCPU Linux VM; the code was throwaway and is not committed. What it measured: (1) Arrow text written into a VARIANT column is stored as one VARIANT string, and arrow-rs's Variant type arrives as an object holding two blobs, so neither stores your value. (2) The staging cast stored all 21 edge values as real VARIANT values and failed no batch: 128 levels of nesting, -0.0, the 64-bit limits, U+0000, non-ASCII text and nulls inside arrays. The cast appends the text to a staging table, then runs INSERT ... SELECT s::JSON::VARIANT in the same transaction. Its two quirks do not arise here: a top-level null is never stored, since the spec omits that column, and a client value cannot hold duplicate keys. (3) The json build feature adds 0.94 MiB and 10 s to a 32-minute build, and needs no download. (4) The definition can be written as an Arrow struct without the json feature, so only this answer decides whether the build needs it. (5) A temporary Parquet file for each batch also works, but it is slower, needs the parquet feature and its crates, and rejects values 128 levels deep. At 100,000 rows: text writes 61–133k rows/s, peaks at 66–79 MiB of memory and makes a 7.0–7.5 MiB file; VARIANT writes 32–42k rows/s, peaks at 132–174 MiB and makes a 5.3–6.0 MiB file. A file is capped at 25 MiB, about 350,000–475,000 of these rows. Which type should declared json columns have? It is needed before MVP planning; if it stays open, VARCHAR stays, marked Derived.

- Answer, typed in place of an option: "We will go with option 1 VARCHAR for now, but the json serializer should sort the keys and any other methods for increasing consistency within the data (better compression, etc.). The reason we are going with this over VARIANT is that AWS and GCP's managed Iceberg does not support VARIANT. Databricks has limited support. Within the collector we will consider giving the option to covert it to VARIANT, especially if the destination is ducklake."
- Option 1, the option the answer names, was "Compact text in VARCHAR (Recommended)", whose description was: Leaves: json as VARCHAR holding the compact JSON text the row size counts; the build has no json feature. Why, measured: about half the peak memory inside the host's process and about twice the write rate of VARIANT, and the build stays as research 34 measured it. Costs: files 14–30% larger in the measurement; a query on a field inside parses the text each time. A later layout version can move to VARIANT once duckdb-rs decodes Arrow Variant; a union of old and new files then needs the old text cast as JSON.
- The other options shown: "VARIANT, through SQL" and "DuckDB's JSON type".

**Repeat bytes**, put again. Ticket 45, question 10, put again with the tests and prior art you asked for. Measured on DuckDB v2.0.1, from Rust and Python: a closed file's bytes did not change when it was opened read-only or read-write, or checkpointed, and two PUTs of it gave the same SHA-256. A killed file recovered twice gave identical bytes. Renaming it before recovery, or rebuilding it from its rows, does change them, because DuckDB writes the file's name and a random id into it. Neither arises under the spec: a push requires a recovered file with no log, and a closed file is never rebuilt. Not run: a different DuckDB version, such as an upgraded sweeper, reopening a closed file between a push and its repeat. It is the one route to a false mismatch the run found. Prior art, read by the remote agent and to be spot-checked in review: Stripe, AWS's Builder's Library and the IETF Idempotency-Key draft compare a repeat with the original, for a reason that fits Transect: to catch a key reused with a different request. SQS, Kafka, NATS and Azure Service Bus bound their memory, but they forget the key itself, so a late repeat is stored twice. Your bounded set is safe only if it forgets the hash, never the record that the file was stored, which the receiver keeps to recognise repeats. No comparable splits them, so that rule would be marked Derived. The hash adds 32 bytes to that record, about 32 MiB a million files. Should a receiver compare? If yes, the next dialog asks what a mismatch gets. It is needed before MVP planning; if it stays open, no comparison stays, marked Derived.

- Answer, typed in place of an option: "Let's disambiguate. Are we talking about the thing that we're using for tests or are we talking about the actual production collector that we're going to build? "
- The options shown: "Yes; keep every hash (Recommended)", "Yes, while the hash is held", "No; tests compare bytes" and "No; tests compare rows (today)".
- The question is put again in the next dialog, naming the test receiver and the real collector apart.

Corrections to the dialog above, from the first review (Astra and Neon, triaged) and the run's addendum (research 45, section 8). The dialog's text stands as it was put. None is put again, for the reason each gives.

- **Declared json**, option 1: "files 14–30% larger" divided by the wrong size. At 100,000 rows the text files (7.01 and 7.51 MiB) were 17% and 43% larger than VARIANT's (6.01 and 5.26 MiB); 14% and 30% are how much smaller VARIANT's were (research 45, section 4). The answer's reason was that AWS's and GCP's managed Iceberg do not support VARIANT, not size, so the corrected figures could not have changed it.
- **Declared json**, point (5): at 100,000 rows the temporary Parquet route was slower than text, but not always slower than the staging cast: 31.5k against 32.2k rows/s in batches of 1,000, and 46.8k against 42.4k in batches of 10,000, and with lower peak memory in both (116.1 against 131.9 MiB, and 150.8 against 173.7 MiB). The answer's reason rules out every VARIANT route.
- **Repeat bytes**: the run's first archive held no code for some results the question used, so its addendum ran them again. The checkpoint, rename and rebuild results held: a plain CHECKPOINT on a closed file with no log writes nothing, as DuckDB's source shows. "A killed file recovered twice gave identical bytes" held only for a small log, or with one thread: a large log replayed into several row groups gave different bytes with 2 or 4 threads. That does not reach the answers, which rest on a closed file not changing when it is read: a file is recovered once, in place, before its first push.
- **Repeat bytes**: Kafka does not always store a late repeat twice; research 45 reads it as either rejecting the repeat or storing it twice. The IETF draft lets a server compare a repeat (MAY) and does not require it. "No comparable splits them, so that rule would be marked Derived" misused "Derived", as the correction after the next dialog says. The answer here was a request to disambiguate, and the next dialog put the choice again.

#### Dialog answered 2026-12-11 07:34 UTC

**Who compares**, question 10 put a third time. Ticket 45, question 10, put a third time, with the two receivers named apart. In this ticket "a receiver" means any server the client pushes to: the protocol in the hand-back is what each one must do. In the MVP that is only the test receiver, which lives in the Python tests and is never published (ticket 40). The real collector comes after the MVP and is not built in this repository (CONTEXT.md), but it must follow the same protocol, so whatever binds "a receiver" binds it too. The client behaves the same under every option; only the answer to a mismatch reaches it, and the next dialog asks that if anything compares. From the run: a closed file's bytes never changed when it was read, so a correct client always sends the same bytes, and a SHA-256 is 32 bytes a file. Which should compare a repeat's bytes with the stored file's? It is needed before MVP planning; if it stays open, neither compares (the test receiver compares rows), marked Derived.

- Answer: "Both; the collector may bound"
- The option's description: Leaves: the protocol says a receiver compares a repeat while it still holds that file's hash. It may keep only a bounded set of recent hashes, your suggestion, but never forgets that a file was stored, and a repeat whose hash is gone is confirmed again without comparing. The test receiver keeps every hash. Cost: a late repeat to the real collector, after an outage or a sweep, goes unchecked. The rule is Derived, since no comparable splits the hash from the record.
- The other options shown: "Both, every hash kept (Recommended)", "Only the test receiver" and "Neither (today)".

**Definition**, question 1 put again. Ticket 45, question 1, put again only because your last answer gave a reason that may reach it: you kept json as text because AWS's and GCP's managed Iceberg do not support VARIANT. You chose VARIANT for transect.tables.definition, a few rows in each pushed file, and with json as text it would be the file's only VARIANT. Whether that matters depends on whether transect.tables ever reaches a lake. A collector that reads it while ingesting and loads only the data tables never sends it there. A collector that copies whole files (COPY FROM DATABASE, research 44) would have the VARIANT column refused by a managed Iceberg. Also measured: duckdb-rs cannot decode VARIANT, and casting it to VARCHAR without the json feature gives DuckDB's display form, not JSON, so a Rust collector would need that feature to read definition as JSON. Keep VARIANT, or make definition text like json? It is needed before MVP planning; if it stays open, VARIANT stays, as you answered.

- Answer: "Text, like json (Recommended)"
- The option's description: Leaves: definition as VARCHAR holding the definition's compact JSON text, keys sorted like json's, so nothing in the file is VARIANT. Why: your reason, applied to the whole file. Every table loads into any Iceberg, any DuckDB or Rust reader gets JSON text with no extension, one JSON encoding serves the whole file, and the collector can convert it to VARIANT where the destination takes it, such as DuckLake. Cost: a query on a field inside parses the text, which is a few rows a file. It changes your earlier answer.
- The other option shown: "Keep VARIANT".

**Provenance**, a point research 44 found. Ticket 45, a point research 44 found (Q1.5), which is not decided yet. transect.tables holds namespace, name and definition, with no run id or file number; transect.file, in the same file, names them once. A reader that unions many files' transect.tables loses which file each definition came from, unless it adds that per row itself, as a literal or read_duckdb's filename column. The collector ingests one file at a time and knows its run and file from the request, so it never loses it. It need not be decided now: a later layout version can add these columns, and unions pad them with NULL in older files. Should transect.tables carry run_id and file_number? If it stays open, it carries neither, marked Derived.

- Answer: "No; readers add it (Recommended)"
- The option's description: Leaves: transect.tables as it is (namespace, name, definition); the union example shows a reader adding the file to each row. Why: the collector never needs it, each file names its run once in transect.file, and a later layout version can add it with nothing broken. Cost: a reader that unions files must add it.
- The other option shown: "Add run_id and file_number".

Corrections to the dialog above, from the first review (Neon, triaged). The dialog's text stands as it was put.

- **Who compares.** The chosen option ended "The rule is Derived, since no comparable splits the hash from the record". That misused "Derived": in this ticket it marks what no answer covers, and the maintainer chose this rule. That no comparable splits the hash from the record means none justifies it. The bounded set was the maintainer's own suggestion ("having the receiver or collector only storing the most recent hashes, a bounded set"), so the label could not have changed the answer, and it is not put again.
- **Definition.** "Also measured" covered two facts, and only the second was measured: casting VARIANT to VARCHAR without the json feature gives DuckDB's display form (research 45, C6). That duckdb-rs cannot decode VARIANT was read in its source (research 44, Q1.17), not run. The answer applied the maintainer's own reason to the whole file, and neither fact's source changes that reason, so it is not put again.

#### Dialog answered 2026-12-11 07:37 UTC

**Mismatch**, the follow-up to question 10. Ticket 45, the follow-up to question 10. You chose that receivers compare a repeat's bytes, the collector perhaps only while it still holds the hash. What should a receiver answer when they differ? Facts: a mismatch never clears on retry, since a closed file's bytes do not change. Every file of a run goes oldest first, and the next waits until the one before is confirmed, refused or deleted (ticket 40). In ticket 40 you chose "Drop on a clear refusal" because one bad file would otherwise hold up the rest of its run; in ticket 43 you chose 500, an ordinary error, for broken producer data, so that nothing is deleted. The receiver already holds the first push, the whole original file. A different repeat comes either from a client bug (a rebuilt file, or two files claiming one run id and number) or from the unrun case of another DuckDB version rewriting a closed file. The test receiver also records any mismatch as a test failure. It is needed before MVP planning; if it stays open, a mismatch gets 500, an ordinary failure, marked Derived.

- Answer: "Refuse it, 422 (Recommended)"
- The option's description: Leaves: a receiver answers 422 with {"refused": true, "run_id": ..., "file": n, "reason": "the repeat's bytes differ from the stored file"}. The client deletes the file, counts its rows once as lost with one WARNING giving the reason, and the run's next file goes. Why: it is a clear refusal by your ticket 40 rule, since no retry can change it, so it holds nothing up. The receiver keeps the original, so the count is too high, not too low, when the repeat held the same rows. The IETF Idempotency-Key draft also answers 422 to a key reused with a different body. Cost: a false mismatch deletes the local copy, though the receiver still holds the first push.
- The other options shown: "Ordinary failure, 409" and "Confirm; receiver records it".

### What the answers settle, and the change to make from them

This was drafted before the specification changed, and the specification now holds each rule that a choice changed. "Derived" marks what no answer covers. Every name in the file and the request is exact. This ticket edits neither ticket 40 nor ticket 43: where it replaces a passage of their hand-backs, it names the passage, and the hand-back here wins. Every passage it does not name still stands and is read with this one: for example ticket 40's "The receiver's address", "A refused file" and its rule that a file with no rows is never pushed, and ticket 43's rule that a receiver reads each row's run from `_transect_run_id` and accepts a file with several runs' rows.

**How the answers fit together.**

- **Definition.** The maintainer first chose VARIANT. When the json question was answered, they gave a reason that reached the definition too, so it was put again, and they chose "Text, like json". So `definition` stays as tickets 40 and 43 left it, VARCHAR holding the JSON text, with one change: its keys are sorted. The component stays a key of each definition, where ticket 43 put it, and `transect.tables` keeps its three columns ("No; readers add it").
- **Declared json.** VARCHAR holding the compact JSON text, as today, with the keys sorted: "the json serializer should sort the keys and any other methods for increasing consistency within the data". The other methods are Derived, below. The maintainer's reason: "AWS and GCP's managed Iceberg does not support VARIANT. Databricks has limited support. Within the collector we will consider giving the option to covert it to VARIANT, especially if the destination is ducklake." So nothing in the file is VARIANT, and the build needs no json feature.
- **Tenant.** "Flat level columns" replaces ticket 40's answered name `_transect_tenant`, as its option said, with one column for each declared level.
- **Request.** "PUT, 201 then 200" replaces the POST and the 200 of ticket 40's chosen previews, as its option said. The client now confirms on either status.
- **A repeat's bytes.** Every receiver compares a repeat's bytes with the stored file's ("Both; the collector may bound"). A repeat that differs is refused with 422 ("Refuse it, 422"). The real collector may forget old hashes, but never that a file was stored.
- **The three answered points the ticket names.** POST and 200 change, and the request's option said so. The `_transect_` field name for the tenant changes, and the tenant's option said so. The component's place in the definition does not change. The record shows the notice in each chosen option and in the request question's own text. The descriptions of options not chosen were not recorded, so it cannot show whether "Normalised rows" said that it moves ticket 43's placement of the component; it was not chosen, so it changed no answer.

### Layout version 1, as tickets 40, 43 and 45 leave it

Every table and column of a pushed file. "Never" in the NULL column is a rule of the layout, not a SQL constraint: the file declares none (below). The "Set by" column names the ticket that set the column and, after a semicolon, the ticket that set its type. An answer is quoted, and a marker says what no answer covers.

| Table | Column | Type | NULL | Set by |
| --- | --- | --- | --- | --- |
| `transect.file`, one row | `layout_version` | INTEGER, always 1 | never (Derived) | 40, Derived; 45, "Signed, as today" |
| | `run_id` | UUID | never (Derived) | 40, Derived; 45, "UUID" |
| | `file_number` | BIGINT, 1 or more | never (Derived) | 40, Derived; 45, "Signed, as today" |
| `transect.tables`, one row for each table with rows in the file | `namespace` | VARCHAR | never (Derived) | 40, Derived, kept by 45, "No; readers add it"; Derived (40), not put again |
| | `name` | VARCHAR | never (Derived) | 40, Derived, kept by 45, "No; readers add it"; Derived (40), not put again |
| | `definition` | VARCHAR, the definition's JSON text (below) | never (Derived) | 40, Derived, and 43, "In transect.tables JSON"; 45, "Text, like json" |
| `transect.producers`, one row for each run with rows in the file | `run_id` | UUID | never (43) | 43, "The run id"; 45, "UUID" |
| | `service` | VARCHAR | never (43) | 43, "Require service"; Derived (43), not put again |
| | `host` | VARCHAR | allowed | 43, "Auto with opt-out"; Derived (43), not put again |
| | `process` | VARCHAR | allowed | 43, "Require service"; Derived (43), not put again |
| | `pid` | BIGINT | allowed | 43, "Auto with opt-out"; 45, "Signed, as today" |
| | `parent_run_id` | UUID | allowed | 43, "Optional parent_run_id"; 45, "UUID" |
| Each data table `<namespace>.<name>` | `_transect_run_id` | UUID; names a row of `transect.producers` in the file | never (43) | 43, "The run id"; 45, "UUID" |
| | `_transect_position` | BIGINT, 1 or more, unique within its run | never (Derived) | 40, "_transect_ prefix, short list"; 45, "Signed, as today" |
| | `_transect_observed_time` | TIMESTAMPTZ, microseconds | never (Derived) | 40, "_transect_ prefix, short list"; 45, "TIMESTAMPTZ for both" |
| | `_transect_attribution` | VARCHAR: `attributed`, `unattributed` or `untenanted` | never (Derived) | 40, "_transect_ prefix, short list"; 45, "VARCHAR" |
| | `_transect_tenant_<level>`, one for each level the table declares; none on a tenant-free table | VARCHAR | on an unattributed row, every one is NULL; on an attributed row, none is | 45, "Flat level columns", in place of 40's `_transect_tenant`; 45 |
| | each declared column, by its declared name | boolean BOOLEAN, integer BIGINT, float DOUBLE, text VARCHAR, bytes BLOB, timestamp TIMESTAMPTZ, json VARCHAR holding the JSON text (below) | an absent value is NULL (40, Derived) | 40, Derived; 45 for timestamp ("TIMESTAMPTZ for both") and json (option 1, "Compact text in VARCHAR", with the keys sorted); the rest Derived (40), not put again |

**The definition.** JSON text, written as every json value is (below), of an object with these keys, all always present, as tickets 40 and 43 give them, Derived in both except that the component is a key of the definition (43, "In transect.tables JSON"): `columns` (an array of objects `{"name": <text>, "required": <boolean>, "type": <type>}`, where `<type>` is one of the seven names in the table above, such as `"integer"`), `component` (an object `{"name": <text>, "version": <text or null>}`, or null), `key` (an array of the key columns' names; empty for a time series table), `kind` (`"time_series"` or `"keyed_state"`), `tenant_levels` (an array of the level names in declared order; empty if tenant-free) and `tenant_scope` (`"tenant_scoped"` or `"tenant_free"`). They are listed here in the order the text holds them. The order of keys never meant anything; the order of `tenant_levels`, which does, is an array's. Derived (40): a receiver ignores keys it does not know.

**The JSON text, for json values and the definition.** The maintainer: "the json serializer should sort the keys and any other methods for increasing consistency within the data (better compression, etc.)".

- Every object's keys are sorted, at every depth (45). Derived: by Unicode code point, which is the order of their UTF-8 bytes. An array keeps its order.
- No spaces between tokens, and non-ASCII characters written as themselves (40, Derived).
- Derived, for consistency: one serializer, in the core, writes every json value and every definition, so equal values always give equal text. A string escapes only what JSON requires: `"`, `\` and U+0000 to U+001F, with `\b`, `\f`, `\n`, `\r` and `\t` where they exist and `\u00` with two lower-case hex digits otherwise. An integer is written in plain decimal. A float is written with the fewest significant digits that read back as the same 64-bit float, always with a fraction or an exponent so that it stays a float (`1.0`, not `1`), and -0.0 as `-0.0`. When it takes an exponent, and how the exponent is written, is one fixed choice the build makes; it is not settled here.
- Derived: the row size counts this text, and this text is stored, as ticket 40 says.
- A client value cannot hold a key twice, so sorting never has to choose between two. Inferred: equal values stored as equal text compress better, and group and compare as equal in a reader.

**No constraints ("None").** The file declares no primary key, foreign key, UNIQUE, NOT NULL, CHECK or index, in any table. "Never NULL", "names a row of `transect.producers`" and "one row for each slot" are rules of the layout, which the client keeps. A receiver that finds one broken answers 500, as ticket 43 chose for broken producer data ("500, keep and retry"). So no constraint can make a stored batch fail.

**One row for each keyed slot.** A keyed state table holds one row for each slot within a file, as ticket 40 says. A slot is its table, its attribution, its tenant levels when attributed, and its key values; unattributed rows form slots of their own (the specification's `shares_slot_with`). Within a file the row with the highest `_transect_position` is the slot's value, whatever order the rows were stored in (`StoreSupersededKeyedRow`). With no unique index, the client keeps this itself, in the transaction that stores a batch:

1. It keeps each slot's highest position in the batch.
2. It removes from the file any row of that slot with a lower position.
3. It adds the batch's row only if no row of that slot with a higher position is left.

Derived: how is left to the build. Both of these match tenant levels with IS NOT DISTINCT FROM, so that NULLs match:

- a delete and an insert from a staging table;
- MERGE INTO.

The run measured both on DuckDB v2.0.1 (research 45, C10 and T4). Each kept one row for each slot, NULL tenant levels and a stale batch included, on an integer key in a tenant-scoped table, the only shape run. The delete and insert was 2.6 to 10 times faster.

**The tenant level columns.** Derived:

- Transect reserves the prefix `_transect_tenant_` for these columns: no other `_transect_` field will start with it, so a level name can never clash with one.
- A receiver finds a table's level columns by joining `_transect_tenant_` to each name in the definition's `tenant_levels`, in that order. The declared order lives only there, since the order of columns means nothing (ticket 40).
- A level column is not one of the "`_transect_` columns it does not know" that ticket 43 lets a receiver ignore.
- A data table breaks the layout if it lacks a level column for a name in `tenant_levels`, has a `_transect_tenant_` column for no name there (on a tenant-free table, any such column), or has a level column NULL on an attributed row or set on an unattributed one. A receiver that finds one answers 500, as "None" chose for the rules it named.
- A level name of up to 63 characters makes a column name of up to 80. DuckDB v2.0.1 accepted an 80-character one through DDL, the appender and a reader (research 45, C9). A PostgreSQL-backed DuckLake that keeps inlined data in PostgreSQL might not, past 46 characters (research 44, section 2.4; Inferred there, and the collector's business).

**The passages this replaces.** In ticket 40's hand-back:

- Under "What is pushed", the request bullet ("The request: `POST ...`").
- The layout bullet: its sub-bullets on `transect.file`, `transect.tables` (the key order of `definition`), each data table (`_transect_tenant`, a STRUCT) and the column types (timestamp TIMESTAMP, "TIMESTAMP is DuckDB's type without a time zone ...").
- The sentence "A keyed state table holds one row for each slot", which the paragraph above extends.
- Under "What is pushed", the Derived sentence that a receiver that cannot read a file's storage format, or finds another run id or file number inside it, "must not refuse the file". It now holds for a file the receiver has not stored; a repeat of a stored file is answered as a repeat (Derived, under "The request as chosen").
- Under "Confirmation and repeats", the first bullet's 200, and "A 200 with another body ...", which now reads "A 200 or 201 with another body ...".
- The second bullet, "Derived: it does not compare the bytes, so a repeat whose bytes differ is confirmed too", which the request below replaces.
- Under "Row size and the queue", "compact means no spaces between tokens and non-ASCII characters written as themselves, and the same text is stored": the JSON text above adds the sorted keys and the other rules.
- Under "The test receiver", the first bullet's "record as a test failure a repeat whose rows differ", which now compares bytes (below), and the third, whose tenant levels are now read from the level columns.
- "A worked example".
- Under "For ticket 42", the item on SQL keywords as `_transect_tenant` fields: a level is no longer a field name, so `_transect_tenant_order` needs no quoting. A keyword as a namespace, table or column name still does. Also the item "Opening a closed file to count its rows, read-only, leaves its bytes unchanged and no log beside it", which research 45 ran (C11).

In ticket 43's hand-back, under "The layout in the file, as ticket 43 adds to it":

- `transect.producers`' types, and "Derived: the types, and that `run_id` and `parent_run_id` are lower-case UUIDs with hyphens". They are UUID; the request path and the JSON answers keep the lower-case text form.
- `_transect_run_id VARCHAR`.
- "Derived: a receiver ignores a `_transect_` column it does not know in a data table", which the level columns now qualify (above).
- The paragraph on a file whose producer data is broken ("The receiver answers 500 and does not refuse it ..."). Its 500 now holds for a file the receiver has not stored; a repeat of a stored file is answered as a repeat (Derived, under "The request as chosen"). Its 415, for a format version the receiver does not know, still holds on every push.
- The list of what makes producer data broken ("Derived: producer data is broken when the file breaks the layout's own rules ..."). It stands. For two of its items, a NULL in a column the layout says is never NULL and a `_transect_run_id` that names no producer row, the 500 is now also answered by "None". A receiver that finds two rows for one keyed slot also answers 500 ("None"), and, Derived, so does one that finds another broken rule of the layout above, such as a missing level column.

Also in ticket 43's hand-back, "A worked example", a section of its own.

### The request as chosen

- **Method and path:** `PUT <endpoint>/v1/runs/<run id>/files/<file number>` (45, "PUT, 201 then 200"; the path is ticket 40's). The run id is in its lower-case text form with hyphens, and the file number is decimal.
- **Headers,** as ticket 40 gives them, Derived there except that each push says which format it uses: `Content-Type: application/vnd.transect.duckdb; version=1` and `Content-Length`. The body is the closed file.
- **A first store:** `201 Created`, with `Content-Type: application/json` and `{"confirmed": true, "run_id": "<run id>", "file": <number>}`, only after the receiver has safely stored the whole file. The receiver keeps the SHA-256 of the body as it received it, beside its record that it stored that file. Derived: it never hashes its stored copy again, since a checkpoint that writes, after a change or with `PRAGMA force_checkpoint`, changes a file's bytes (research 45, section 8). Derived: no `Location` header, since the file is at the URI the client named (RFC 9110, section 15.3.2, as research 44 Q5.9 reads it).
- **A repeat,** the same run id and file number again: the receiver stores nothing and hashes the body ("Both; the collector may bound").
  - If the SHA-256 is the stored file's, it answers `200 OK` with the same body.
  - If it differs, the receiver keeps the file it has and refuses ("Refuse it, 422"). It answers `422` with `{"refused": true, "run_id": "<run id>", "file": <number>, "reason": "the repeat's bytes differ from the stored file"}`.
- **Bounded hashes.** A receiver may keep only a bounded set of recent hashes, but it never forgets that a file was stored. A repeat whose hash it no longer holds is confirmed again with 200, without comparing. Derived: how many it keeps, and which it forgets first, is the receiver's business. The test receiver keeps every hash.
- Derived: a push of a file that the receiver is still storing is not yet a repeat. The receiver answers an ordinary error, and the client tries again later.
- Derived: a receiver compares only a whole body of `Content-Length` bytes. A body that ends short is an ordinary failure, never a refusal, so the file is tried again.
- **The client** confirms a file on 200 or 201 with that body naming the run and file just sent. A 200 or 201 with any other body, or for another run or file, is an ordinary failure. The rest of ticket 40's reading stands, Derived there: at most 64 KiB of body read, the content type and unknown keys ignored, redirects not followed.
- The client's side of a refusal is unchanged, so a refused repeat is handled like any refusal. The client deletes the file and counts its rows once as lost, with one WARNING giving the reason, and the run's next file goes. Ticket 40's reason for dropping on a clear refusal applies: no retry can change the bytes of a closed file (research 45, C11), so a mismatch would otherwise hold up the run's later files. The receiver keeps the original, so the count is too high rather than too low when the repeat held the same rows.
- 422 with `{"refused": true, ...}`, for the file just sent, is the only refusal, as in tickets 40 and 43. These are ordinary failures:
  - 415, for an unknown format (Derived, 40);
  - 500, for a storage format the receiver cannot read, or an inner run id or file number that differs (Derived, 40), or broken producer data (43, "500, keep and retry");
  - 500, too, for a NULL in a column the layout says is never NULL, a `_transect_run_id` that names no producer row, or two rows for one keyed slot (45, "None"), and for any other broken rule of the layout that a receiver finds, such as a missing level column (Derived).
- Derived: a receiver makes the checks that answer 500 above, on the file's contents, only on a file it has not stored. It reads the format from the header first, on every push, so a repeat in a format it does not know gets 415. A correct client's repeat never does: the content type names the layout version (Derived, 43), a closed file is never written again (40), and a newer receiver keeps reading every older version (Derived, 43). A repeat in a format the receiver knows is recognised by run id and file number alone and stores nothing (40, "Whole file"), so once its whole body has arrived it is answered as a repeat, whatever it holds: one that differs, broken or not, gets 422 while its hash is held. This assumes that a file that got 500 is not stored. If it were, its next push would be confirmed as a repeat, where "500, keep and retry" (43) has it wait for a fix. It is a proposed reconciliation of the answers, not one of them, and ticket 41 puts it to the maintainer.
- Why the bytes can be compared (research 45, C11, on DuckDB v2.0.1):
  - A closed file's bytes stayed the same when it was opened read-only or read-write, and when a plain `CHECKPOINT` or `FORCE CHECKPOINT` ran on it: on a file with no log these write nothing (the addendum, section 8, read in DuckDB's source). A checkpoint that does write, after a change or with `PRAGMA force_checkpoint`, writes a new header, as research 44 (Q5.10) read.
  - Two PUTs of it gave the same SHA-256.
  - Two recoveries of copies of one killed file gave identical bytes for a small log. A large log replayed into several row groups did so only with one thread; with 2 or 4 threads even two recoveries at the same count differed (section 8).
  - Renaming a file before recovery, or rebuilding it from its rows (a new file gets a random id), changes its bytes, and recovering it again from a copy can (C11 and section 8; research 44, Q5.10, read the random id in source). None arises: a file with a log is recovered once, in place, under its claim, before its first push, since a push requires a file with no log (`is_ready_to_push_for`); and a closed file is never written again (ticket 40). Derived: the client never recovers a copy of a file.
  - Not run: a different DuckDB version reopening a closed file between a push and its repeat.
- **Prior art** (research 45, section 5, read by the remote run and spot-checked in review). Stripe and AWS's Builder's Library compare a repeat with the original, and the IETF Idempotency-Key draft lets a server do so (MAY). Their stated reason is to catch a key reused with a different request, and it fits Transect, so they justify comparing. The draft's 422 for a mismatched fingerprint informs the status. No comparable forgets the hash while keeping the record forever, so none justifies the bounded rule. It rests on the maintainer's answer, "Both; the collector may bound"; only how many hashes a receiver keeps, and which it forgets first, is Derived (above).

### A worked example

This is ticket 43's example in the chosen types: the same task run, file and rows. A parent with run `0192f3a0-9100-7a00-8001-2b4c6d8e0f10` starts the task. The task runs in pod `billing-worker-7c9f8b-xk2pq` as pid 4821. A third-party library, `acme_http_client` 2.3.1, declared `ops.request_log`. The application declared `ops.job_state` with no component. Positions 3 and 4 were earlier values for job 7, replaced in the same file.

The file, whether the task pushed it or the parent swept it after the task was killed. The definitions are wrapped here for reading; the stored text has no spaces or line breaks. UUIDs and times are shown as DuckDB prints them, the times in UTC.

```text
transect.file       layout_version 1, run_id 0192f3a1-7c2e-7b10-9a41-5d2f8e6c0b17, file_number 1

transect.producers  run_id 0192f3a1-7c2e-7b10-9a41-5d2f8e6c0b17, service billing-worker,
                    host billing-worker-7c9f8b-xk2pq, process ingest_task, pid 4821,
                    parent_run_id 0192f3a0-9100-7a00-8001-2b4c6d8e0f10

transect.tables     ops, request_log, {"columns":[
                      {"name":"path","required":true,"type":"text"},
                      {"name":"status","required":true,"type":"integer"},
                      {"name":"ms","required":false,"type":"float"}],
                      "component":{"name":"acme_http_client","version":"2.3.1"},
                      "key":[],"kind":"time_series","tenant_levels":["org","env"],
                      "tenant_scope":"tenant_scoped"}
                    ops, job_state, {"columns":[
                      {"name":"job","required":true,"type":"integer"},
                      {"name":"status","required":true,"type":"text"}],
                      "component":null,"key":["job"],"kind":"keyed_state",
                      "tenant_levels":["org"],"tenant_scope":"tenant_scoped"}

ops.request_log
_transect_run_id  _transect_position  _transect_observed_time    _transect_attribution  _transect_tenant_org  _transect_tenant_env  path  status  ms
0192f3a1-...0b17  1                   2026-12-08 10:00:00.10+00  attributed             acme                  prod                  /a    200     12.5
0192f3a1-...0b17  2                   2026-12-08 10:00:00.31+00  unattributed           NULL                  NULL                  /b    500     NULL

ops.job_state
_transect_run_id  _transect_position  _transect_observed_time    _transect_attribution  _transect_tenant_org  job  status
0192f3a1-...0b17  5                   2026-12-08 10:00:01.02+00  attributed             acme                  7    done
```

`0192f3a1-...0b17` is shortened here. The file holds the whole id, as a UUID. A json value, had a table declared one, is stored the same way: `{"z":1,"a":[true,null]}` becomes the text `{"a":[true,null],"z":1}`.

The push, whose confirmation is lost:

```text
PUT /v1/runs/0192f3a1-7c2e-7b10-9a41-5d2f8e6c0b17/files/1 HTTP/1.1
Host: collector:8080
Content-Type: application/vnd.transect.duckdb; version=1
Content-Length: <size of the file>

<the file>

The receiver stores the file and its SHA-256, and answers 201 Created.
The connection breaks before the answer arrives. The client keeps the file,
adds 1 to push_failures, logs a first warning, and waits a random time of up
to 1 second.
```

The repeat is the same request with the same file. The receiver already has file 1 of that run. It hashes the body, finds the SHA-256 it kept, stores nothing and answers:

```text
HTTP/1.1 200 OK
Content-Type: application/json

{"confirmed": true, "run_id": "0192f3a1-7c2e-7b10-9a41-5d2f8e6c0b17", "file": 1}
```

The client deletes the file and counts two rows of `ops.request_log` and one of `ops.job_state` as purged.

Had a client bug rebuilt file 1 before the repeat, its bytes would differ, if only in the random id DuckDB writes into a new file (research 45, section 8; research 44, Q5.10). The receiver keeps the file it has and answers:

```text
HTTP/1.1 422 Unprocessable Content
Content-Type: application/json

{"refused": true, "run_id": "0192f3a1-7c2e-7b10-9a41-5d2f8e6c0b17", "file": 1,
 "reason": "the repeat's bytes differ from the stored file"}
```

The client deletes its copy, counts its three rows once as lost with one WARNING giving the reason, and pushes the run's next file. The test receiver also records the mismatch as a test failure. A collector that had already forgotten file 1's hash would have answered 200, as above.

### A union example, not run

Built from research 44's sources (B4, Q1.5 and Q2.18) and the layout above; nobody ran it. Two files from two runs of `billing-worker`:

- File `a.duckdb` is the file above.
- File `b.duckdb` comes from a later version. Its `ops.request_log` declares the tenant levels `["org","region"]`, adds the column `bytes_out` (integer) and no longer declares `ms`.

With both files attached read-only, `UNION ALL BY NAME` matches columns by name and fills a column a file lacks with NULL:

```sql
ATTACH 'a.duckdb' AS a (READ_ONLY);
ATTACH 'b.duckdb' AS b (READ_ONLY);

SELECT * FROM a.ops.request_log
UNION ALL BY NAME
SELECT * FROM b.ops.request_log;
```

The result has the columns `_transect_run_id`, `_transect_position`, `_transect_observed_time`, `_transect_attribution`, `_transect_tenant_org`, `_transect_tenant_env`, `path`, `status`, `ms`, `_transect_tenant_region` and `bytes_out`. A row from `a` has NULL `_transect_tenant_region` and `bytes_out`; a row from `b` has NULL `_transect_tenant_env` and `ms`. Derived: a NULL level column does not by itself mean a row is unattributed. A reader tells the two apart by `_transect_attribution` and by the `tenant_levels` of the row's own file.

Any reader of these files needs DuckDB 2.0.0 or later, since the bundled v2.0.1 writes storage version 69 by default, which older releases cannot open (research 44, B1). `read_duckdb`, from DuckDB 1.5.0, can also read many files at once (B4):

```sql
SELECT *, filename
FROM read_duckdb('runs/*.duckdb', schema_name = 'ops', table_name = 'request_log',
                 union_by_name = true);
```

It fails if any matched file lacks the table (research 44, B4). A file holds a data table only if it holds rows for it (ticket 40), so a reader lists the files that hold `ops.request_log`, or attaches them one by one.

`transect.tables` names no run or file ("No; readers add it"). Each file's one-row `transect.file` supplies them:

```sql
SELECT f.run_id, f.file_number, t.* FROM a.transect.tables t, a.transect.file f
UNION ALL BY NAME
SELECT f.run_id, f.file_number, t.* FROM b.transect.tables t, b.transect.file f;
```

A field inside a definition is read from its text, for example `t.definition::JSON ->> 'kind'`, which needs DuckDB's json extension in the reader. The Python package has it built in (research 45, section 2).

Not run, and so not known:

- the whole example;
- the column order of the result, which means nothing anyway;
- whether `read_duckdb` and `UNION ALL BY NAME` give the same types for UUID and TIMESTAMPTZ columns. Research 44 found both combine identical types unchanged (B4, Q3.7 and Q3.15), and every file of layout version 1 has the same types.

### For ticket 42, the decision record

- The file layout above, still version 1.
- The oldest bundled DuckDB the choices need, Derived from research 44's bearings on versions: every chosen type is in DuckDB's core from v0.3.2 or earlier (UUID from v0.3.0, TIMESTAMPTZ from v0.3.2, VARCHAR, INTEGER and BIGINT from v0.1; Q2.16, Q3.5, Q3.13, Q3.28), and declaring no constraint needs nothing. Of the two ways to keep one row for each slot, delete and insert from a staging table is documented from v0.10, and MERGE INTO needs v1.4.0 (Q4.29). So no choice needs a release newer than the pinned v2.0.1, the only release anything here ran on. The crate's Arrow appender was read only at 1.20001.0 (research 44, B3), and a reader needs DuckDB 2.0.0 or later for the storage format (B1).
- The bundled DuckDB needs no extension: the build stays `duckdb` `=1.20001.0` with only `bundled` and `appender-arrow`, as research 34 measured it. Nothing in the file is VARIANT or JSON-typed, the definition and json values are written as text, and TIMESTAMPTZ needs no icu to be created, written, checkpointed and read back as an instant (research 45, C7).
- Derived: the client turns extension autoloading and autoinstalling off, since the crate's build turns them on by default, and points DuckDB at an empty extension directory. `Config::enable_autoload_extension(false)` turns both off in duckdb-rs 1.20001.0 (research 45, section 2).
- UUID columns take Arrow `FixedSizeBinary(16)` with the `arrow.uuid` extension type, or text; TIMESTAMPTZ takes Arrow `Timestamp(Microsecond, "UTC")` (research 45, C7 and C8).
- One row for each keyed slot: delete and insert from a staging table was 2.6 to 10 times faster than MERGE INTO (research 45, C10 and T4). Which to use is the build's choice.
- One JSON serializer in the core, with the rules above.
- The receiver protocol: PUT, 201 and 200, SHA-256 compared on a repeat, 422 on a mismatch, and a bounded set of hashes allowed. The test receiver keeps every hash and records a mismatch as a test failure.
- The build must still check these, because nobody has run them. If one fails, it goes back to the maintainer.
  - A different DuckDB version reopening a closed file between a push and its repeat: whether it changes the bytes, which would make a false mismatch.
  - The union example.
  - The statement that keeps one row for each keyed slot, on each type a key may hold (boolean, integer, text, bytes and timestamp, TIMESTAMPTZ without icu among them) and on a tenant-free table. Research 45 ran it only on an integer key in a tenant-scoped table (C10).
  - Appending a bytes column through the Arrow appender into BLOB, and reading it back. Nobody ran it: research 44 read the mapping in the crate's source (B3), and research 45 appended binary arrays only into VARIANT columns (C4).
  - The exact text of a float in the JSON text, which the build fixes once (above).
  - Everything research 45 ran was on a 2-vCPU Linux VM, not on macOS, and its timings are rough.
  - Ticket 40's list still stands, less the read-only opening research 45 ran (C11).

### How it ran

- **Agent.** The ticket recommends Claude Code with Opus 5.5, and the coordinating agent was that, in one session, watched by an orchestrating session. `just initialize` and `just install-allium` ran as authorised.
- **Dialogs.** Seven dialogs put eighteen questions: the ten; six re-puts that answers asked for or gave a reason for (question 7 three times, question 10 twice and question 1 once); the follow-up on a mismatch; and the point research 44 found on provenance. The dialog tool has no preview field, so each option's preview opened its description, as the note above the first dialog says.
- **How the answers moved.**
  - The maintainer chose VARIANT for the definition against the recommendation.
  - On declared json they asked for the write path to be explained, then asked whether arrow-rs 57's Parquet Variant support changed it.
  - They then asked for a remote run to test the claims on the write side.
  - With its results, they chose text, for a reason that reached the definition too, which was then put again.
- **Advice before two dialogs.** Astra and Neon gave neutral advice before the tenant and timestamp questions, and on the arrow-rs link, which this session could not open. This ticket does not ask for that. A standing note the session followed does: on ticket 23 the maintainer asked for advice from Neon or Astra on a question that was hard to follow (ticket 23's hand-back, "The verdict's category").
- **Departure: code and the web.** The ticket says it runs no code, and its research file was not to exist. At the maintainer's request in the 04:14 UTC dialog, approved again through the orchestrating session, one remote Antigravity session ran instead. It used Gemini 4 Neon at xhigh effort, and was briefed and directed from here.
  - It built the bundled DuckDB three ways, ran checks C1 to C11 and timings T1 to T4, and read the prior art on repeat checks, read-only.
  - Its code stayed in `~/spike45` on the remote machine, and is not committed.
  - Its report is research 45, which `CONTEXT.md` now lists. After the first review it wrote an addendum, now section 8 of that file.
  - This session itself read no web page. Astra and Neon read sources read-only, for their advice and for their reviews, under the session's authorisation: Astra through `codex --search` and Neon with `curl`.
- **The rest of the brief.** `CONTEXT.md` gains "What ticket 45 decided", and ticket 41's Status says it is ready once this ticket is merged, as the ticket asks. Nothing was pushed.

### Points to know

- **Derived, for ticket 41,** each a receiver or client rule that no answer covers:
  - the JSON text rules beyond sorted keys (one serializer in the core, the order by code point, the escapes, a float's digits, with its exponent form left to the build);
  - the rules for the tenant level columns, and the 500 for any broken rule of the layout beyond the three "None" names, such as a broken level column;
  - an ordinary error for a body that ends short, and for a push of a file still being stored;
  - that a receiver hashes the body as it received it and never its stored copy, sends no `Location` header, and chooses how many hashes to keep and which to forget first;
  - that a receiver reads the format from the header first, on every push, so a repeat in a format it does not know gets 415, which limits ticket 40's "says yes again" for a repeat;
  - that a receiver makes the checks that answer 500 only on a file it has not stored, and stores no file that got 500, so a repeat in a format it knows is answered as a repeat, broken or not, which limits the passages of tickets 40 and 43 that say a file failing those checks is not refused (above);
  - that the client never recovers a copy of a file;
  - that the client turns DuckDB's extension autoloading and autoinstalling off and points it at an empty extension directory.
- **Recovery is not always repeatable.** Two recoveries of copies of a large killed log, replayed into several row groups, gave different bytes with 2 or 4 threads (research 45, section 8). The repeat check stays sound because a file is recovered once, in place, before its first push. A client that recovered copies, or rebuilt files, would get its files refused.
- **Not run, and listed for ticket 42:**
  - a different DuckDB version reopening a closed file between a push and its repeat, the one route to a false mismatch found;
  - the union example;
  - keyed slots on key types other than integer, and on a tenant-free table;
  - a bytes column appended into BLOB;
  - anything on macOS. Research 45's timings came from a 2-vCPU Linux VM.
- **Costs the maintainer accepted:**
  - A late repeat to a collector that has forgotten its hash goes unchecked.
  - A refused repeat counts the file's rows as lost even when the stored first push holds them, so the count can be too high, never too low.
- **The record's limits.** The descriptions of the options not chosen were not recorded. So the record cannot show that "Normalised rows" said that it moves ticket 43's placement of the component, as the first acceptance criterion asks; it was not chosen.
- **Size:** the specification grew from 3,954 to 3,985 lines.

### Review

Two key moments, two rounds each: 42 findings, counting two suspicions promoted to findings, of which 36 are valid and 6 valid in part, some with sub-points judged invalid. The other suspicions were not findings. C and B are findings from the conformance and breakage lenses; CS and BS are the reviewers' suspicions. Numbering restarts in each round.

- **Conformance:** Codex with `gpt-6-astra` (Astra), high effort, with web search, in a read-only sandbox.
- **Breakage:** `agy` with `gemini-4-neon-high` (Neon), fenced in default mode, with `curl` allowed and writes denied. The evidence of its model is the flag and the conversation id.
- **Why these tools:** the ticket names both. Each ran on a copy outside the worktree, given the ticket, `CONTEXT.md`, `REVIEW.md`, the ticket's questions and the work, and every copy was unchanged afterwards. Both may read the web read-only, so both checked research 45's sources as well as their own lens.
- **Same model family:** Neon on `agy` also ran the remote spike whose report is research 45, at a higher effort and in another session.
- **Triage:** separate Claude Opus 5.5 subagents, none of which wrote the work or reviewed it, and none with web access. The first key moment had two, one for each reviewer, and the second had one for both reviewers, since their findings overlapped. Each was resumed for its second round, so there it judged findings on its own first-round fixes. Each wrote its solutions as OLD/NEW pairs in `ai_tmp`, and the coordinating agent merged and applied them.
- **Not reviewed again:** the fixes from the second round of each key moment, since two rounds is the most `REVIEW.md` allows. The coordinating agent read them, and reran the specification gates after each. After the last round it also rewrapped three comments in the specification that the applied pairs had left ragged, and brought the first-round row for the order of checks into line with round 2.
- **Changed by the coordinating agent:** after the first round of the first key moment it asked the remote run for the code and raw output the reviewers found missing. The run's addendum backed most of the results, and it corrected one: recovering a large killed log is not repeatable with several threads. The coordinating agent replaced the triage's narrowing pairs with text the addendum backs, and merged the two triages' corrections to the same dialogs into one block each.

| Moment | Round | Finding | Model | Claim | Verdict | Resolution |
| --- | --- | --- | --- | --- | --- | --- |
| Answers | 1 | C1 | Astra (Codex, `gpt-6-astra`) | The definition's keys, and their presence, lose the Derived marker tickets 40 and 43 gave them | Valid | Marked Derived in both, except that the component is a key of the definition (43). Ignoring unknown keys is Derived (40). |
| Answers | 1 | C2 | Astra | Two passages of ticket 43 that the draft changes are not named | Valid | Ticket 43's rule on unknown `_transect_` columns and its list of broken producer data are named. A receiver also answers 500 for two rows for one slot or a broken level column ("None"). |
| Answers | 1 | C3 | Astra | The descriptions of options not chosen were not recorded, so the change notices cannot be audited | Valid | A note above the first dialog says what was not recorded and cannot be recovered, and what the record shows. "Normalised rows" was not chosen. |
| Answers | 1 | C4 | Astra | "Files 14–30% larger" divides by the wrong size | Valid | A correction after the 07:25 UTC dialog: text was 17% and 43% larger at 100,000 rows. Not put again: the answer rested on managed Iceberg's lack of VARIANT. |
| Answers | 1 | C5 | Astra | Research 45 and the question call the Parquet route slower, against the measurements | Valid | Research 45 states where it was slower and where not; a correction after the 07:25 UTC dialog says the same. |
| Answers | 1 | C6 | Astra | The timing payload's keys are not what the code writes | Valid | Corrected from `format_json_payload`; the addendum confirms them. |
| Answers | 1 | C7 | Astra | The cause of MERGE INTO's slowdown is reported as established | Valid | Marked Inferred. The addendum's `EXPLAIN ANALYZE` places the growth in MERGE INTO's Update operator. |
| Answers | 1 | C8 | Astra | Research 45 gives an unstated reason for the IETF draft's optional fingerprint | Valid | Marked Inferred. |
| Answers | 1 | C9 | Astra | Kafka is said to store a late repeat twice; it may reject it | Valid | Research 45 and a correction after the 07:25 UTC dialog say it rejects or duplicates. |
| Answers | 1 | C10 | Astra | The oldest DuckDB release, which ticket 42 needs, is missing | Valid | Added from research 44's bearings on versions, marked Derived. |
| Answers | 1 | CS1 | Astra | C11's extra probes are not in the archive | Valid (promoted) | The run's addendum supplied their scripts and logs. The checkpoint, rename and fresh-file results held. The thread-count result did not, for a large log, and is corrected in research 45, the hand-back and a correction after the 07:25 UTC dialog. |
| Answers | 1 | CS2 to CS4 | Astra | Two sources and two DuckDB test files could not be opened; the dialogs cannot be authenticated | Not findings | Neon opened all four in its second round. `REVIEW.md` section 1 provides for the dialogs. |
| Answers | 1 | B1 | Neon (`agy`, `gemini-4-neon-high`) | C11's and T4's extra results have no code; the payload keys are wrong; C3's Python readback covers 11 of 21 cases | Valid, C3 in part | As CS1, C6 and C7. The addendum read back all 21 cases natively. |
| Answers | 1 | B2 | Neon | The 500 rules disagree; broken level columns and a short repeat body are unspecified; ticket 43's passages are not named | Valid in part | A receiver answers 500 for any broken rule of the layout. A broken level column, and a body that ends short, which is an ordinary failure, are marked Derived. Ticket 43's passages are named. Invalid: the order of 415 checks, since a repeat carries the same content type. |
| Answers | 1 | B3 | Neon | The hand-back alone lacks the wire details of tickets 40 and 43 | Valid in part | It now says every passage it does not name still stands, with examples, and restores "for the file just sent". The type names were already in the table. |
| Answers | 1 | B4 | Neon | The float rule is ambiguous for a byte-exact size | Valid | Fewest significant digits; the exponent form is left to the build and listed for ticket 42. |
| Answers | 1 | B5 | Neon | `read_duckdb`'s version, two citations, the oldest release and unrun checks | Valid in part | Readers need DuckDB 2.0.0 or later; Q2.18, Q3.7 and Q3.15 cited; the oldest release added; key types and tenant-free tables listed for ticket 42. BLOB appends were judged out of scope here, and added in round 2 (C2). |
| Answers | 1 | B6 | Neon | Three questions misstated research 45 | Valid in part | Corrections after the 07:25 and 07:34 UTC dialogs. Invalid: the 1M-row figures, since the question gave its scale, and the 128-deep point, which the Parquet route does reject. None put again. |
| Answers | 1 | B7 | Neon | Derived markers are missing, and the maintainer's bounded rule is called Derived | Valid, 7c in part | Markers restored on absent values, `namespace`, `name`, the headers and the 500. The bounded rule is credited to the answer, with a correction after the 07:34 UTC dialog. |
| Answers | 1 | B8 | Neon | Four prior-art claims are not in the cited sources | Valid | Stripe's v1 400 and Kafka's exception are marked Unverified; Stripe's advice on content keys removed; AWS informs bounding rather than justifying it; the IETF draft's comparison is a MAY. |
| Answers | 1 | B9 | Neon | "Normalised rows"'s description is not recorded | Valid | As C3. |
| Answers | 1 | BS2 | Neon | B0's metrics file is absent | Valid (promoted) | The addendum rebuilt it from the build's records. |
| Answers | 1 | BS1, BS3 | Neon | The dialogs cannot be authenticated; DuckDB behaviours not run | Not findings | As CS4; the unrun points are on ticket 42's list. |
| Answers | 2 | C1 | Astra | 64 KiB, the redirects and 415 lose ticket 40's Derived marker; research 45 still calls the bounded rule Derived | Valid | Markers restored. Research 45 says no comparable justifies the rule, which the maintainer chose after the run. |
| Answers | 2 | C2 | Astra | A bytes column appended into BLOB is not on ticket 42's list | Valid | Added. |
| Answers | 2 | C3 | Astra | Recovering a copy "changes" its bytes overstates | Valid | It can; the rename and the rebuild do. |
| Answers | 2 | C4 | Astra | Section 8.2a misdescribes SQL `FORCE` | Valid | Rewritten from both reviewers' reading of the source; the conclusion stands. |
| Answers | 2 | C5 | Astra | T4 claims a row-count assertion it does not make | Valid | T1 to T3 assert; T4 prints, and the kept counts are as expected. |
| Answers | 2 | B1, B2 | Neon | As C1 and C4 | Valid | As C1 and C4. |
| Answers | 2 | B3 | Neon | The oldest-release bullet omits Q3.28 | Valid | Cited. |
| Answers | 2 | B4 | Neon | A correction mis-scopes "three of the four cases" | Valid | At 100,000 rows the Parquet route peaked lower in both cases; the correction says so. |
| Answers | 2 | CS, BS | Both | The dialogs cannot be authenticated; Kafka's and Stripe's pages; the first generation-only figures | Not findings | As before. Neon opened both pages and found them verbatim. The addendum reproduced the baseline's magnitude. |
| Hand-back | 1 | C1 | Astra | A repeat that differs and is also broken gets both 422 and "500, never a refusal" | Valid | An order of checks is stated as Derived and listed for ticket 41: the 500 checks are only for a file not yet stored. Round 2 (C1, B1) kept the 415 on every push and called the order a proposed reconciliation of the answers. A file that got 500 was not stored, or its retry would be confirmed (43, "500, keep and retry"). A repeat is known by run id and file number (40, "Whole file"), so it is answered by its hash. |
| Hand-back | 1 | C2 | Astra | `FailPush` and `ThreeOutcomes` give the ordinary failure only for broken producer data | Valid | Both now name two rows for one keyed slot (45, "None"), and another broken rule of the layout as Derived. |
| Hand-back | 1 | C3 | Astra | The summaries move rules between answered and Derived | Valid | Points to know no longer calls the answered 500 Derived, and adds the serializer and the extension setting. `CONTEXT.md` says "one JSON encoding for the whole file", as answered, in place of the Derived serializer. |
| Hand-back | 1 | B1 | Neon | The specification misses the broken layout rules, a short body and a file still being stored | Valid in part | The layout rules as C2. The short body and the file still being stored are wire rules, which the Excludes leave to the hand-back, where they are. |
| Hand-back | 1 | B2 | Neon | The hand-back cites "None" for the level-column 500, which "None" did not name | Valid | Those citations now mark it Derived, and "None" is cited only for the three rules it named. |
| Hand-back | 1 | B3 | Neon | Points to know leaves out Derived rules; `CONTEXT.md` drops the serializer's marker | Valid | As C3, and Points to know adds the `Location` header and the choice of how many hashes to keep. |
| Hand-back | 1 | B4 | Neon | "How it ran" misattributes the advice step, leaves its web reading vague and miscounts the questions | Valid in part | The advice step is credited to the standing note from ticket 23; both uses of the web and their authorisation are named; the count is eighteen questions. Invalid: the web reading was already recorded beside the dialog it served. |
| Hand-back | 1 | B5 | Neon | A stray level column on a tenant-free table has no rule | Valid | The rule now covers every data table, and on a tenant-free table any such column. |
| Hand-back | 1 | CS, BS | Both | The dialogs cannot be authenticated; two DuckDB test files; the gates not run on the copy | Not findings | As before; the gates are below. |
| Hand-back | 2 | C1 | Astra | The order of checks narrows passages of tickets 40 and 43 that are left standing and not named | Valid | Both passages are named and qualified. The rule is called a proposed reconciliation of the answers, which ticket 41 puts to the maintainer. |
| Hand-back | 2 | B1 | Neon | Exempting the 415 on a repeat contradicts `FailPush` and the format rules | Valid | The exemption covers only the 500 checks on a file's contents. The 415 is read from the header on every push, and a correct client's repeat never gets one. |
| Hand-back | 2 | B2 | Neon | As C1 | Valid | As C1. |
| Hand-back | 2 | B3 | Neon | "None" named "Never NULL", so its 500 is answered | Valid | `FailPush`, `ThreeOutcomes` and the hand-back name it as answered, with a `_transect_run_id` that names no producer row. |
| Hand-back | 2 | CS, BS | Both | The dialogs and the standing note cannot be authenticated; two DuckDB test files; the gates not run on the copy | Not findings | As before; the gates are below. |

### Gates

- Baseline: `just check` on the untouched worktree at `8cac790` ended "All checks passed and the worktree is unchanged."
- After the work: `just check-specs` and `just analyse-specs` report "no diagnostics and no findings", and `just check` ended "All checks passed and the worktree is unchanged."
