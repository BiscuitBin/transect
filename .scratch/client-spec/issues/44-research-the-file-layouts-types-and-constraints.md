# 44: Research the file layout's types and constraints

**Status:** handed back on 2026-12-10 (UTC): findings and fit verdicts in the research file, reviewed by Astra and Neon at both key moments, recommending no option; not pushed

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

- [x] The research file opens with the ticket, the dates the sources were read and who authorised the web research
- [x] Each of the five questions has a section. Each option of questions 1 to 4 is judged against Iceberg v2 and v3, DuckLake and a union across files, the tables of the schema `transect` among them
- [x] Question 4 says how a keyed state table keeps one row for each slot under each option
- [x] Question 5 covers RFC 9110, the comparable push protocols with their stated why, `200` against `201`, and comparing a repeat's bytes
- [x] Every claim about another system has a primary source with a link and the date read, or is marked "Unverified" with where was looked; every comparable records the fields "Citing a comparable" asks for
- [x] The file names, for each option of questions 1 to 4, the DuckDB feature it needs, the release that added it, any feature of the `duckdb` crate or `libduckdb-sys` or DuckDB extension it needs, and whether the measured write path can write it
- [x] Nothing listed above as already decided is reopened, no single option is recommended, and each finding that bears on one of the three answered points says so
- [x] Astra and Neon both reviewed at each key moment, separate subagents triaged, and the hand-back lists every finding with its verdict, resolution and model
- [x] A "Hand-back" section summarises the findings and points to the research file
- [x] No tracked file other than this ticket and its research file is changed, and no code is added

## Hand-back

- **Findings:** `research/44-the-file-layouts-types-and-constraints.md`. It answers the five questions, judges every option of questions 1 to 4 against Iceberg v2 and v3, DuckLake 1.1 and a union across files, gives each option a fit under "Citing a comparable", and ends with what the findings bear on for ticket 45. It recommends no option and reopens nothing.
- **What bears most on ticket 45:**
  - A default DuckDB `v2.0.1` file uses storage version 69, which the first application's Python `duckdb 1.2.2` cannot open whatever the column types, unless the file is created with an older `STORAGE_VERSION` (B1). `VARIANT` needs storage from `v1.5.0`, so no setting makes it readable there.
  - `VARIANT` is refused by Iceberg v2 and native in Iceberg v3 and DuckLake 1.1. DuckDB's `JSON` type, `ENUM` and `UBIGINT` are refused when a table is created or copied into Iceberg, and `ENUM` into DuckLake; an insert into an existing compatible table casts them (end to end Unverified).
  - In a union, `JSON` wins over `VARIANT`, and `VARIANT` wins over plain `VARCHAR` (Q1.14, Q1.20, Q3.19).
  - For `_transect_tenant`, `STRUCT` needs nested schema evolution when levels change; `MAP` needs none but loses per-level statistics and partitioning; `VARIANT` needs none but is v3 only; flat columns partition and sort directly but change ticket 40's answered column name.
  - Of the constraints, only `NOT NULL` is kept and enforced by Iceberg and DuckLake; the rest are refused on creation and dropped on insert. The ticket's premise holds for `INSERT OR REPLACE` and `ON CONFLICT`: both need a unique index or key (Q4.28). A keyed state table can still keep one row per slot with no constraint, through `DELETE ... USING` and `INSERT` in one transaction, or through `MERGE INTO` from `v1.4.0` (Q4.29).
  - RFC 9110's target-URI rule matches `PUT` for a client-named URI; it does not forbid `POST` there. Under ticket 40's 200-only client check, a receiver answering `201` then `200` costs one wasted push per file, and one always answering `201` never confirms. Whether a read-only open leaves a closed file's bytes unchanged is shown in source but Unverified at run time (Q5.10).
- **Web:** the maintainer authorised read-only web research for this ticket on 2026-12-09, for the researcher and both reviewers. Nothing was posted, filed or signed in to. Triage subagents had no web access.
- **Who drafted, and a departure.** The ticket recommends Claude Code. At the maintainer's request ("same as others have Neon (`agy --remote-agent`)"), the research was drafted by a remote Antigravity session, `agy` 1.5.27 with `gemini-4-neon-xhigh` (Rex session `session:01a25d14-c39b-79c0-b48e-6d2024e6f65e`), in phases one and two. It ran no code. Four subagent tasks it started failed. It could read the failure of only two, downloads cancelled after a ten-second wait, and it did all the work in its own session. The coordinator, Claude Code with Opus 5.5, wrote the briefs, moved files in and out with SHA-256 checks, and before placing each returned file checked its characters, its link domains and any text addressed to an agent, read its head, its closing section and the researcher's notes, and read the added lines of the local correction round. The rest of each file was read by the reviewers and triagers, not line by line by the coordinator.
- **A second departure.** The remote session's daily environment allowance ran out before the second review's corrections. Asked on 2026-12-10 (UTC), the maintainer chose: "open 2, but you need to capture the context / state form the remote neon." Option 2 was a local `agy` run with `gemini-4-neon-xhigh`. The remote could no longer answer at all, so its context was carried over from what had already been fetched: the file, its notes, the briefs and corrections, its final replies and the URLs it used, taken from its terminal. The local run (conversation `325d6029-45c1-4b5d-93db-02e1a7cd8827`) worked on a copy outside the worktree, with the four file-writing tools denied under `/Users`, the commands curl, mkdir, grep, rg, `sed -n`, head, tail, ls, wc, cat, find, awk, sort, uniq, cut, tr and diff allowed, and no prompts skipped. Some of those commands can write (`curl -o`, `find -delete`, `sort -o`), so the evidence is the check afterwards: every other file of the copy, and the worktree, were unchanged.
- **Independence.** Neon drafted and Neon also reviewed the reasoning lens, as the ticket names it. Astra on Codex is the lens from another model family.

### Review

Two key moments, as the ticket asks: after the findings and before any fit (key moment 1, one round), and before hand-back (key moment 2, two rounds). Sources lens (A): Codex 0.175.0 with `gpt-6-astra`, high effort, read-only sandbox, web search on. Reasoning lens (N): `agy` 1.5.27 with `gemini-4-neon-high`, fenced in default mode on a copy outside the worktree, the file-writing tools denied, curl and reading commands allowed; its model evidence is the flag and the conversation id. Each reviewer's copy was unchanged afterwards. Triage: separate Claude Code subagents with Opus 5.5, one for each lens and round, offline. Through phase two the researcher made every correction, re-reading each source named; where a source disagreed with an instruction it followed the source. The last round's two low findings were fixed by the coordinator with the triagers' three replacement passages, and the coordinator then updated the file's header and closing paragraph to its final state and dates.

Sessions: key moment 1, Codex `01a25df5-d9d8-78d3-85bc-448f4fcadd23`, `agy` `bce1df37-4577-4d7f-94a8-a4f0bb283ee4` (its first run was refused one shell command and gave no reply; it was resumed in the same conversation with more read-only commands allowed, and later rounds started with that list). Key moment 2, round 1: Codex `01a25e21-e2b3-7de1-aeb4-1945443194c8`, `agy` `dfe5811e-90b4-4ea5-8fa3-32894aa555b5`. Round 2: Codex `01a25e7c-258c-7193-ab23-c91219778ad4`, `agy` `077a6ba5-5adf-4571-bcb6-007eb6b8015c`.

| Moment, round | Finding | About | Verdict | Resolution |
| --- | --- | --- | --- | --- |
| 1, 1 | A1, N1 | a `JSON` and `VARIANT` union said to give `VARIANT` | Valid (N1 in part) | Corrected in Q1.14, Q1.20, Q3.19 and the bearings: the alias rule runs first, so the union gives `JSON`; the `JSON`-to-`VARIANT` conversion happens only on a cast. `read_duckdb` with `union_by_name` uses the same rules. |
| 1, 1 | A2 | refusal on creating a table extended to inserts | Valid | Q1.12, Q3.18, Q3.25, Q3.33, Q3.35 and the bearings separate creating or copying a schema, which is refused, from inserting into an existing compatible table, which casts; `UBIGINT` fails above 2^63 - 1. End to end Unverified. |
| 1, 1 | A3 | Iceberg v3 defaults left out of struct evolution | Valid | Q2.2 distinguishes v2 from v3 and says what `duckdb-iceberg` does. |
| 1, 1 | A4 | `201` then `200` said to retry for ever | Valid | Q5.9 separates one wasted push from an always-`201` receiver whose file is re-pushed until the disk limit drops it. |
| 1, 1 | AS1 | schema ids said to increase monotonically | Valid in part | Iceberg's `schema-id` is described as unique; DuckLake's `schema_version` is cited to the page that says it increases. |
| 1, 1 | N2 | DuckLake said to refuse sorting by a nested field | Valid in part | Partitioning stays refused; `SET SORTED BY` accepts extraction expressions (Q2.3, Q2.7, Q2.13, Q2.17), pruning Unverified. |
| 1, 1 | N3 | Iceberg v3 implied to allow a new required column | Valid | Q4.16, Q4.18 and the bearings: neither v2 nor v3 can, because Transect's declaration carries no default. |
| 1, 1 | N4 | 3.5x index slowdown carried without its scale | Valid in part | Every mention gives the 554 million row benchmark and is Unverified at Transect's scale. |
| 1, 1 | N5 | release of `duckdb_appender_create_query` | Valid | The source corrected the reviewer and the instruction too, and the researcher followed it: added as unstable in `v1.4.0`, stable in `v1.5.6` (Q4.29). The final round confirmed this. |
| 1, 1 | N6 | a timestamp cast marked Unverified that source settles | Valid in part | Q3.11 states the cast without `icu`; only whether `icu` loads stays Unverified. |
| 1, 1 | N7 | closing bearings list only the alternatives' costs | Valid in part | Rebuilt so every option, today's included, has the same weight, with a line for question 5. |
| 1, 1 | NS1 | a named `ENUM` may union differently | Rejected for the option studied | Q3.26 now says it covers an inline `ENUM`; a named one is Unverified. |
| 1, 1 | NS2, NS3 | sources the reviewer did not open | Coverage only | None. |
| 2, 1 | A1 | `VARIANT` shredding threshold misstated | Valid | DuckDB shreds row groups of at least 30,000 rows; whether Transect's qualify is Unverified. |
| 2, 1 | A2 | RFC 9110 said to reserve `POST` for server-chosen URIs | Valid | Fit 5.1 states the rule only in the direction the RFC does. |
| 2, 1 | A3 | timestamp shift not conditioned on `icu` | Valid | Fits 3.2.1 and 3.2.2 and the bearings make it conditional. |
| 2, 1 | A4 | PostgreSQL's mechanisms and an unsourced reason | Valid | Q4.6 separates the mechanisms; the concurrency reason is labelled Inferred and only informs. |
| 2, 1 | A5 | unsourced "multi-gigabyte" ground for tus | Valid | Replaced with tus's documented conditions; still "informs". |
| 2, 1 | AS1 | sources the reviewer could not open | Coverage only | None; the researcher checked the pins. |
| 2, 1 | N1 | `DELETE ... USING` said to work in every release and type | Valid | Q4.29 and Fit 4.7 give the releases, `VARIANT` from `v1.5.0`, and mark nested matching Unverified. |
| 2, 1 | N2 | "only" an explicit cast runs the JSON conversion | Valid | Q1.20: any cast to `VARIANT`, an insert's included. |
| 2, 1 | N3 | `element_at` returns a list | Valid | Q2.7 uses `map_extract_value`. |
| 2, 1 | N4 | missing-key rule cited to the docs, not the source | Valid | Q2.14 cites `variant_extract.cpp`. |
| 2, 1 | N5 | a foreign-key bug counted as a cost | Valid in part | Q4.7 keeps the fact; Fit 4.2 says it does not apply to `transect.producers`. |
| 2, 1 | N6 | join figure without its scale | Valid | The bearings and Q3.1 give the benchmark and mark it Unverified at Transect's scale. |
| 2, 1 | NS1, NS2 | nested comparison; coverage | Valid in part; coverage only | Folded into N1. |
| 2, 2 | A1 | tus two-step flow overstated | Valid | Q5.6 and Fit 5.1 say Creation With Upload can finish in one request; the line numbers rest on the reviewer's quote, as the text says. |
| 2, 2 | N1 | Python `duckdb` said to ship `icu` without a version | Valid | Q3.13 is scoped to DuckDB 2.0's docs, with `duckdb 1.2.2` Unverified (Q3.11). |

### Open points

- The last round's fixes were not reviewed again: `REVIEW.md` allows two rounds at each key moment. Both findings were low and change no fit.
- The tus line numbers in Q5.6 and Fit 5.1 come from the sources reviewer and were not re-read by a researcher.
- The corrections marked more claims Unverified, all run-time or end-to-end behaviour this ticket could not run. The researcher's notes list them by round; they are kept in the worktree's `ai_tmp/client-spec/44/44-notes.md`, which is not committed.

### Gates


- Baseline, on the untouched worktree at `ab2130d`: `just check` ended "All checks passed and the worktree is unchanged."
- Hand-back, with the ticket and research file changed: `just check` ended "All checks passed and the worktree is unchanged." `git status --short` lists only this ticket and its research file, before the commit.
