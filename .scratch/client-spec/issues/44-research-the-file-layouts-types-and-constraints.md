# 44: Research the file layout's types and constraints

**Status:** ready: ticket 43 is merged

**Blocked by:** ticket 43, merged, which completes layout version 1. Ticket 45 waits for this ticket.

**External precondition:** Web research must be authorised in the session that picks this up. Nothing else gates it.

**Recommended agent:** Claude Code, Opus 5.5 (`claude-opus-5-5`), high effort.

**What to build:** Findings that let the maintainer choose the types and constraints of layout version 1, and the method and status code of a push, in ticket 45. Each option is judged against two needs: appending the file's tables to Iceberg or DuckLake, and unioning them across many files over time as columns change. The ticket reports. It recommends no single option, runs no code and does not edit the specification. Ticket 45 puts the choices to the maintainer.

**Why it exists:** Tickets 40 and 43 set layout version 1 of the pushed DuckDB file, and most of its types are "Derived": an agent filled them in and the maintainer never chose them. On 2026-12-09 the maintainer asked, verbatim:

> create tickets to further review / refine the metadata tables.
> e.g.:
> - transect.tables.definition should it be a VARIANT type?
> - _transect_tenant, in duckdb should this be a VARIANT type?
> - should we or should we not have foreign keys, indexes, primary keys, or any other such constraints? I would lean towards no.
>
> Some considerations:
> - how will our decisions impact our ability to append these tables to data stored in Iceberg or Duck Lake?
> - how will our decisions impact our ability to union the tables across databases over time as columns and such change?
>
> Also:
> - Should the HTTP request be a PUT instead?  Are we making the endpoint idempotent?
>
> If any of these are already decided in existing decisions, let me know, and we don't need to rehash anything that's already decided.

In the same session they chose that this work comes before ticket 41, as research and then a decision.

**Already decided. Do not research these as open, and do not reopen them:**

- **The endpoint is idempotent.** Ticket 40's "Whole file" answer: the receiver recognises a repeat by run id and file number, stores nothing and confirms again. Only the Derived detail that a repeat's bytes are not compared was never put to the maintainer.
- **Columns carry no ids** (ticket 20).
- **A declared table version or definition hash** is open question 13, deferred until after the MVP (ticket 38).
- **A push sends the whole DuckDB file, and DuckDB is the local store** (tickets 39 and 40).
- **The collector's internals are out of scope.** Iceberg and DuckLake come in only as places the rows must be able to go.

Three points were part of an answer, and are revisited only because the maintainer asked on 2026-12-09. The request above asks about `PUT` itself. The plan the maintainer approved on 2026-12-09 for tickets 44 and 45 adds the rest: flat `_transect_tenant_<level>` columns and normalised rows among the options, and "Also 200 against 201, and whether a repeat should compare bytes". The names of the `_transect_` fields are not Derived (ticket 40), so flat `_transect_tenant_<level>` columns would change an answered name. `POST` was in the preview of the chosen "Whole DuckDB file" option, and the 200 status in that of the chosen "Whole file" option (ticket 40), though ticket 40's hand-back marks the request Derived. The component is kept in the `definition` JSON of `transect.tables` (ticket 43, "In transect.tables JSON", whose option said `transect.tables` keeps its three columns), so normalised rows would move an answered placement, and a `definition` of another type than JSON text, such as `VARIANT`, would no longer be the JSON the answer names. Say so wherever a finding bears on any of them.

**Read first:**

- `CONTEXT.md`, "The pre-MVP tickets", "Standing guidance from the maintainer", "Citing a comparable" and "Research files".
- Ticket 40's hand-back: "What is pushed", "Confirmation and repeats", "A refused file", the test receiver and the worked example.
- Ticket 43's hand-back: "The layout in the file, as ticket 43 adds to it" and the worked example.
- `research/39-comparing-the-storage-candidates.md` and `research/34-duckdb-as-the-local-store.md`, for the DuckDB versions in play. The measured bundled DuckDB is `v2.0.1`, through `libduckdb-sys 1.20001.0`; the first application uses the Python package `duckdb 1.2.2`. No release of the bundled DuckDB is pinned for the MVP.
- `research/15-table-definitions-over-time.md`, for what Iceberg and others do when a definition changes, and `research/29-columnar-compression-of-time-series-tables.md`.

**Where the layout's columns are.** Answer each question below for every place it applies:

- Run ids: `transect.file.run_id`, `transect.producers.run_id`, `transect.producers.parent_run_id` and each data table's `_transect_run_id`.
- Timestamps: `_transect_observed_time`, and the declared column type `timestamp`.
- JSON: `transect.tables.definition` and the declared column type `json`.
- The tenant: `_transect_tenant`, on tenant-scoped tables only.
- Other columns: `_transect_attribution`, `_transect_position`, `transect.file.layout_version`, `transect.file.file_number` and `transect.producers.pid`. The maintainer added these on 2026-12-09, after the draft review.

**What to research.** For questions 1 to 4, judge each option against appending to Iceberg (format versions 2 and 3) and to DuckLake, and against unioning files across layout and definition changes: `UNION ALL BY NAME`, reading many files at once, a column added, an optional column left out, and a table whose tenant levels differ between files. The tables of the schema `transect` are unioned too: say what a union of `transect.tables` or `transect.producers` across files keeps and loses, such as which file a definition came from. For each option, say what the bundled DuckDB must support, from which release, and which feature of the `duckdb` crate or of `libduckdb-sys`, or which DuckDB extension, it needs. The build ticket 34 measured sets `default-features = false` with the features `bundled` and `appender-arrow`, and research 27 lists `parquet`, `json` and `bundled-icu` as optional parts of the `bundled` build. Say too whether the write path ticket 34 measured, `Appender::append_record_batch`, can write the option's type. Judge question 5 against RFC 9110, the comparable push protocols and ticket 40's rules instead.

1. **`definition`.** JSON text in a `VARCHAR` (today), DuckDB's `JSON` type, `VARIANT` (if the bundled DuckDB has it, and whether its storage format is stable), or normalised rows such as a table of columns.
2. **`_transect_tenant`.** A `STRUCT` (today), a `MAP`, `VARIANT`, or flat `_transect_tenant_<level>` columns. It must hold up when one table's tenant levels differ between files.
3. **Other types.** `UUID` against `VARCHAR` for the run ids; `TIMESTAMP` against `TIMESTAMPTZ`; how the declared `json` type is stored; and the types of the other columns listed above, such as `VARCHAR` against an `ENUM` for `_transect_attribution`.
4. **Constraints.** Which of a primary key, a foreign key, `UNIQUE`, `NOT NULL`, `CHECK` and an index are worth having. Weigh each against its cost on writes and in file size, and say whether Iceberg and DuckLake keep it, check it or drop it. Raise one point: keeping one row for each keyed slot may need a unique index in DuckDB, for `INSERT OR REPLACE` or `ON CONFLICT`. Say how else a keyed slot could be kept to one row. The maintainer's leaning, verbatim: "should we or should we not have foreign keys, indexes, primary keys, or any other such constraints? I would lean towards no." Cite it as a leaning, as "Citing a comparable" says.
5. **The request.** `PUT` against `POST` for `/v1/runs/<run id>/files/<n>`, under RFC 9110's rules on idempotent methods and on the target URI. What comparable push protocols use and why: for example S3 `PutObject`, OTLP/HTTP, Prometheus remote write and tus. Also `200` against `201` for a first store and for a repeat, and whether a receiver should compare a repeat's bytes, and if it does, what it answers when they differ. Ticket 40 left unchecked whether opening a closed file read-only leaves its bytes unchanged; say what that means for comparing them. Ticket 40's test receiver compares a repeat's rows, not its bytes (Derived); say how the two differ.

**What the findings bear on.** Iceberg field ids and schema versions bear on column ids and on open question 13. Report what they bear on, and reopen neither.

**Sources:** documentation, specifications and source code, cited as "Citing a comparable" in `CONTEXT.md` says. This ticket runs no code: `AGENTS.md` lets only tickets 34 to 37 build throwaway code. A claim that only running DuckDB would show is marked "Unverified", with where was looked.

**Research file:** `.scratch/client-spec/research/44-the-file-layouts-types-and-constraints.md`. It opens as "Research files" in `CONTEXT.md` says: the ticket, the dates the sources were read and who authorised the web research. It then holds one section for each question, with each option's fit against the needs above, then a section on what the findings bear on for ticket 45. That section reports. It decides nothing.

**Out of scope:** the collector's internals; how rows are moved into Iceberg or DuckLake; column ids and a declared version or hash; a format other than DuckDB; encryption and sign-in; anything after the MVP except where an option would close it off.

**Adversarial review:** Follow `REVIEW.md` at two key moments: once the findings are written and before any fit verdict, and before hand-back. At each, request both reviews: the sources lens from Codex with Astra (`gpt-6-astra`, high effort), and the reasoning lens from Antigravity (`agy`) with Neon (`gemini-4-neon-high`), fenced. The reviewers need the same web authorisation as this ticket. Triage with separate subagents. Questions to put to them:

1. Does each source say what the file claims about Iceberg, DuckLake, DuckDB and RFC 9110, at the version cited?
2. For each option, does the file show what happens when files with different columns or tenant levels are unioned?
3. Does a finding depend on a DuckDB feature that the bundled release may not have?
4. Does the file reopen anything listed above as already decided, or recommend a single option?
5. Is the maintainer's leaning on constraints cited as a leaning and not as a fact?

**Acceptance criteria:**

- [ ] The research file opens with the ticket, the dates the sources were read and who authorised the web research
- [ ] Each of the five questions has a section. Each option of questions 1 to 4 is judged against Iceberg v2 and v3, DuckLake and a union across files, the tables of the schema `transect` among them
- [ ] Question 4 says how a keyed state table keeps one row for each slot under each option
- [ ] Question 5 covers RFC 9110, the comparable push protocols with their stated why, `200` against `201`, and comparing a repeat's bytes
- [ ] Every claim about another system has a primary source with a link and the date read, or is marked "Unverified" with where was looked; every comparable records the fields "Citing a comparable" asks for
- [ ] The file names, for each option of questions 1 to 4, the DuckDB feature it needs, the release that added it, any feature of the `duckdb` crate or `libduckdb-sys` or DuckDB extension it needs, and whether the measured write path can write it
- [ ] Nothing listed above as already decided is reopened, no single option is recommended, and each finding that bears on one of the three answered points says so
- [ ] Astra and Neon both reviewed at each key moment, separate subagents triaged, and the hand-back lists every finding with its verdict, resolution and model
- [ ] A "Hand-back" section summarises the findings and points to the research file
- [ ] No tracked file other than this ticket and its research file is changed, and no code is added
