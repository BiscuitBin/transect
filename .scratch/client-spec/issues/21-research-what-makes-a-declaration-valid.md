# 21: Research what makes a declaration valid

**Status:** handed back on 2026-12-01: findings in the research file, recommending no answer; pushed and opened as pull request #20 at the maintainer's request

**Blocked by:** None (can start immediately).

**External precondition:** Web research must be authorised in the session that picks this up.

**What to build:** The maintainer can see what comparable systems allow and refuse when a table, a metric or a schema is declared, and why, before deciding open question 20. This ticket delivers findings. It recommends no answer, does not edit the specification and adds no code.

The maintainer asked for it on 2026-12-01, in ticket 20, answering open question 20 with "Research first". The option read: "A follow-up ticket, written on this branch, researches validity rules in comparables, citing research 15's incidental evidence. The question and its interim stay as they are."

Open question 20, at the time of writing, by its gist: what makes a declaration valid. In its words: "What makes a declaration valid: which table, namespace and column names are allowed, which columns may form a keyed table's key and whether their order matters, and what happens to a column name that collides with a field the client adds? Until decided, the only declarations refused are one that omits the tenant scope and one that conflicts with an earlier declaration." Check it against `docs/specs/transect-client.allium` before relying on it.

What the specification proposes today. Check each before relying on it:

- **Two refusals only.** A declaration that omits the tenant scope, or repeats a namespace and name with any difference, fails loudly and changes nothing (`DeclareTable`, `LoudFailure`).
- **The key.** A keyed state table's key is a list of column names, compared as written, order included, until open question 20 is decided (`TableDefinition`).
- **Fields the client adds.** The hand-over carries, beside each row's values, its position, observed time, attribution and tenant (`surface HandOver`). Whether a declared column may share one of those names is part of open question 20.
- **Names.** Columns are known by their names, and carry no ids (decided in ticket 20). A table is known by its namespace and name, until open question 10 is decided.

What to investigate:

- **Names.** Which characters, lengths, cases and reserved words comparables allow in a table, namespace or column name, whether they compare names with case folded, and why.
- **Keys.** Which columns comparables allow in a key or an identifier, whether an optional or floating-point column may be one, whether order matters, and why.
- **Collisions.** What comparables do when a declared name collides with one the library or the store adds itself, and why.
- **When the check runs.** Whether each refuses an invalid declaration at declaration, at first use or downstream, and why. Declaring fails loudly here; whether that should hold for a table declared during a run is researched separately in ticket 23.

Where to start: `research/15-table-definitions-over-time.md`, "Open question 20: what makes a declaration valid". It records incidental evidence only: how five comparables treat an identical redeclaration; OpenTelemetry's case-insensitive instrument names; the Prometheus Python client's check against the suffixes it adds; Protocol Buffers' reserved names; and Iceberg's rule that float, double and optional fields cannot be identifier fields, with a stated reason for the optional ones only. None of it was surveyed for its why.

Related open questions, by number and gist. Say what the evidence bears on each. Do not resolve them:

- 20: what makes a declaration valid.
- 10: whether every table belongs to exactly one namespace, and whether there is a default namespace.

**Research file:** `research/21-what-makes-a-declaration-valid.md`, created by the agent that works this ticket. `CONTEXT.md`'s table of research files lists it. Follow "Citing a comparable" in `CONTEXT.md`: a comparable justifies only with a reason its authors stated and an argument that the reason fits this client; otherwise it informs.

**Adversarial review:** Follow `.scratch/client-spec/REVIEW.md` with the lenses for research, sources and reasoning, at two key moments: after the findings are drafted and before any fit verdict is written; and before hand-back. Questions to put to the reviewers:

1. Does each source say what the research file claims, and is every quotation verbatim? Is each "why" stated by the system's own authors?
2. Does each fit argument face the differences: a table here has typed and required columns, a keyed table's key identifies a slot, and the client adds fields of its own to each row it hands over?
3. Does the file recommend or imply an answer to open question 20 or 10?

- [x] Each comparable records every field under "Citing a comparable" in `CONTEXT.md`, with the stated why quoted and linked, or "No stated rationale found" with where was looked
  - Note at hand-back: C8 (Spark, Hudi, Arrow and Parquet) is brief, read for one theme each. Spark's why is quoted; for Hudi, Arrow and Parquet no why was looked for, and their constraints and costs were not examined. The file says so in C8 and under "Candidates not examined, or dropped".
- [x] Names, keys, collisions and when the check runs are each covered, with at least one comparable that chose otherwise
- [x] The file says what the evidence bears on open questions 20 and 10 and recommends an answer to neither
- [x] A "Hand-back" section appended to this ticket summarises the findings and points to the research file
- [x] The adversarial review ran at each key moment as `REVIEW.md` says, and the hand-back lists every finding with its verdict, its resolution and the reviewing model
- [x] No tracked file other than this ticket and its research file is changed, and no code is added

## Hand-back

The work is in `research/21-what-makes-a-declaration-valid.md`, beside the issues folder. This section summarises it. The file reports and recommends nothing: open questions 20 and 10 are still open in the specification, and the specification, `CONTEXT.md` and every other ticket are unchanged.

### The maintainer's answers before the work

Given on 2026-12-01, before the work started:

- **Web research** is authorised for this ticket, for the author, its survey subagents and its reviewers. It was read-only, and nothing was posted, filed or sent.
- **Network recipes:** `just sync` and `just install-allium` could run if the baseline needed them. It did not, and neither was run.
- **Reviewers:** the sources lens on Codex with `gpt-6-astra`, and the reasoning lens on Antigravity (`agy`) with `gemini-4-neon-high`, at both key moments. `REVIEW.md` names Codex and Claude Code only; agy is the maintainer's choice for this ticket. Triage on fresh Claude Code subagents on Claude Opus 5.5, the model the author ran on.

### Baseline and gates

- `just check` on the untouched worktree, before any change, ended: `All checks passed and the worktree is unchanged.`
- `just check` with this hand-back and the research file in place ended the same way. Only this ticket and its research file change against `main`, and no code is added.

### Findings

Fourteen comparables, in four groups: telemetry libraries (C1 Prometheus, C2 OpenTelemetry), schema languages (C3 Avro, C4 Protocol Buffers), table formats (C5 Iceberg, C6 Delta Lake, C7 Paimon, C8 Spark, Hudi, Arrow and Parquet, briefly) and databases and stores (C9 PostgreSQL, C10 DuckDB, cited as a leaning, C11 SQLite, C12 ClickHouse, C13 BigQuery, C14 Elasticsearch, briefly). Each records what it does, its stated why, quoted and linked with the speaker named, or "No stated rationale found" with where was looked, an inferred why labelled "Inferred", the constraints behind the choice, and its costs and dissent.

Every source was fetched again by the author at a pinned tag or commit, or for a vendor page on the read date, and every quotation was checked by script as a substring of that text: 186 quotations at the last check, 167 exact and 19 matching once whitespace or markup is collapsed, none missing. Line anchors and the short quotations inside sentences were checked the same way, and every file cited only by path was fetched at its pin and read against its claim.

- **Names.** The comparables range from an ASCII grammar or close to it (among them Avro's specification, Protocol Buffers, OpenTelemetry's instrument names and BigQuery's columns) to any UTF-8 (among them Prometheus since 3.0, OpenTelemetry's attribute keys and Iceberg), with a list of refused characters in between (Delta). Case is compared as written, compared with case folded, or folded on input, sometimes differently for different names in one system. Stated reasons: interoperation across languages and backends for a narrow grammar (avro-9, pb-10, otel-29); holding other systems' names, and that rewriting cannot be undone and makes names collide, for a wide one (prom-21, prom-22); and reasons on case folding, key words and length.
- **Keys.** Floating point is allowed by some and refused by others: Iceberg, for a stated reason about NaN and -0 (ice-10), and BigQuery, Protocol Buffers' map keys and ClickHouse's partition key by default, with no reason found. JSON-like values are refused by Iceberg, Paimon, Delta's partition columns, BigQuery and, Inferred, PostgreSQL's `json`, with comparability as the reason where one is given, and allowed by PostgreSQL's `jsonb` and, Inferred, by DuckDB, as text, and by OpenTelemetry's map values. Optional key columns are refused, made required, or allowed with NULLs distinct or equal. Order sets a sort order or an index's use where it matters; no source read gives order a role in whether two keys are the same (Inferred).
- **Collisions with names the system adds.** Refused (PostgreSQL, Paimon, Delta, the Prometheus clients), hidden by the user's column (SQLite, DuckDB, ClickHouse, Spark by default), renamed (the Prometheus server, Spark, Delta's row tracking), merged or dropped (OpenTelemetry), or not checked (Iceberg's core, which reserves ids). Stated reasons: the system defines the name itself; a user's column made the system's unreachable; a prefix keeps the names apart.
- **When the check runs.** At declaration, at registration, at first use, at each write, downstream or never; several checks can be switched off or are skipped on load. Stated reasons: failing at creation rather than at runtime (paimon-11), never failing the application after initialisation (otel-19, otel-20), reading data already written (avro-10, avro-11), old programs loading new schemas (pb-8), and tables stored by an earlier version staying loadable (ch-8).
- **Namespaces.** Exactly one with a named default (PostgreSQL, DuckDB, SQLite, ClickHouse, Paimon), optional and empty or absent (Avro, Protocol Buffers, Iceberg), required (BigQuery; OpenTelemetry's meter, which tolerates an empty name), or none (Prometheus, Delta's protocol).
- **Research 15's incidental evidence** was checked again. Four of its five claims are confirmed, with additions: among them, client_golang checks fewer suffixes than client_python, and only at gather; and Iceberg's reason for refusing float and double was found in review (ice-10). Its evidence on an identical redeclaration was not checked again, being outside the four themes.

**Fit.** The file lists this client's constraints K1 to K10 from the specification and `CONTEXT.md`, and gives for each comparable what holds, what does not, and its use. No comparable justifies. Each stated reason a fit line weighs reaches this client only through a step the specification leaves open or the researcher inferred, most often the hand-over's form (open question 15) and what receives it, or what `same_key` does with a key's values; or it has no counterpart in today's specification; or it concerns the comparable's own users' tools or its existing files; or its own premise is disputed (Delta's, on Parquet). A stated reason no fit line weighs informs at most. The strict reading of "justifies" is the maintainer's answer in ticket 15 (2026-11-25), which the file cites.

### What the findings bear on

- **Open question 20.** Names: what the collector and any store behind it accept is outside the specification, and the specification compares names as written. Keys: `same_key` is a black box, and how it treats NaN, -0, JSON text or an absent value is not defined; whether a key column must be declared, required or unrepeated, and whether a keyed state table's key may be empty, is not stated. Collisions: the specification's hand-over carries the added fields beside `row.values`, so whether they meet the columns in one set of names depends on the hand-over's form (open question 15) and on what the collector or a store does. When the check runs: declaring already fails loudly; a declaration during a run is ticket 23's.
- **Open question 10.** The stated reasons found are for having namespaces: separate parties using one name, and logical groups. Whether several parties declare tables through one client, or tables from different applications meet downstream, is not said by the specification or is outside it. What a namespace promises beyond a name is open question 9.

Neither question is answered. At the second key moment the sources reviewer found no recommendation in either round, apart from wording on the hand-over's form; the reasoning reviewer named wording that leaned, and it was fixed. The fixes from the last round were checked for neutrality by its triage only, not by a reviewer.

### Adversarial review

Every review ran as `REVIEW.md` says, with the lenses for research, at two key moments: after the findings were drafted and before any fit verdict was written; and before hand-back, on the whole file. Each key moment ran two rounds, the most `REVIEW.md` allows. Each reviewer was given the ticket, `CONTEXT.md`, `REVIEW.md`, the research file and the specification, with the ticket's questions (at the first key moment, question 1 only), and neither saw the other's findings.

- **Sources lens:** Codex, codex-cli 0.172.0, `gpt-6-astra` at default effort (medium), read-only sandbox, live web search. Each session header recorded the model. Apache JIRA's browse pages failed in the first round; the six JIRA quotations were then opened through JIRA's REST API, by the triage and by Codex in a re-run, and all were verbatim.
- **Reasoning lens:** Antigravity `agy` 1.5.21, `--model gemini-4-neon-high --mode plan --sandbox`, which self-reported Gemini 4 Neon. Preflight showed it cannot open a URL and is refused shell commands in headless mode, so it reviewed from the research file and the author's re-fetched source copies under `ai_tmp/research-21/sources/`, with an index, using file-reading tools only.
- **Preflight**, before the survey: Codex opened a pinned raw GitHub file, a GitHub issue comment and a sqlite.org page and quoted lines found nowhere in the repository; agy read a tracked file, a gitignored file and all 3,259 lines of research 15.
- **Triage:** every finding by a fresh Claude Code subagent on Claude Opus 5.5 (valid, partly valid, invalid with evidence, or out of scope). Where a triage reply was cut off, the rest was asked for and received. The author re-opened the sources each fix depends on and re-ran the quotation check after each round.
- **Not reviewed again:** the fixes from the first key moment's second round were first reviewed at the second key moment; the fixes from the second key moment's second round, the last allowed, were not reviewed again. Nor were two edits the author made at hand-back: a grammar fix in the open question 10 summary, and a clause in the fit's closing sentence for Delta's disputed reason (delta-6), which fitted none of its other cases.
- The review and triage files are under `ai_tmp/client-spec-review/21/`, which is not committed. "Astra" is Codex with `gpt-6-astra`; "Neon" is agy with `gemini-4-neon-high`.

| Key moment, round, lens (model) | # | Finding | Verdict | Resolution |
| --- | --- | --- | --- | --- |
| 1, 1, sources (Astra) | 1 | prom-26's lead-in read a rule on consistent label sets as a rule on not validating names | Valid | Lead-in narrowed; prom-17 named as the rule that still requires validation |
| 1, 1, sources (Astra) | 2 | PostgreSQL does not fold only ASCII: high-bit characters go through `tolower()` in a single-byte encoding | Valid | pg-13 quoted in full; an encoding note added to C9 |
| 1, 1, sources (Astra) | 3 | ClickHouse does not skip every key check on load, and a source comment gives a reason for one | Valid | "When the check runs" rewritten per check; ch-8 quoted; "No stated rationale" and "Inferred why" narrowed |
| 1, 1, sources (Astra) | Suspicion 1 | Six JIRA quotations not opened | Not a finding on accuracy | Triage checked all six through JIRA's REST API; Astra then opened all six by that route and found them verbatim, with the speakers the file names |
| 1, 1, sources (Astra) | Suspicion 2 | GitHub author associations not confirmed | Invalid | Every association checked with `gh api` and correct |
| 1, 1, sources (Astra) | Suspicion 3 | Negative rationale claims not proved | Not a finding | Beyond finding 3, none found wrong |
| 1, 1, sources (triage) | New | ice-12 is rdblue's, under a lead-in naming only aokolnychyi | Valid | Both speakers named |
| 1, 1, reasoning (Neon) | 1 | Hudi's helper presented as Hudi's policy | Partly valid | Heading and summary qualified; the helper's other reading noted, Inferred |
| 1, 1, reasoning (Neon) | 2 | DuckDB's index misdescribed as in-memory; JSON equality as text, and PostgreSQL's `json` against `jsonb`, unstated | Partly valid | Corrected in C9 and C10; the `same_key` comparison carried to the fit section |
| 1, 1, reasoning (Neon) | 3 | Constraints missing: flat namespace of added names, SQL text, equality semantics | Partly valid | SQL text added to C9 to C13; SQLite's distinct NULLs quoted (sqlite-8); PostgreSQL's refusal of a second row; Iceberg's ids. The added-name and slot points carried to the fit section |
| 1, 1, reasoning (Neon) | 4 | As sources 1 | Valid | As sources 1 |
| 1, 1, reasoning (Neon) | 5 | otel-21 gives no "because"; otel-25 records divergence, not a reason | Partly valid | otel-21 extended to its decision, its link marked Inferred; otel-25 moved to "What it does"; View names added to "No stated rationale found" |
| 1, 1, reasoning (Neon) | 6 | paimon-6 explains normalising nullability either way, not why keys are required by default | Valid | Reworded; required-by-default added to "No stated rationale found"; Flink SQL named from pull request 9094 |
| 1, 1, reasoning (Neon) | 7 | BigQuery's dots are separators; `_total` and Elasticsearch's dots are not invalid names | Valid | C13 corrected; the summary bullet split by kind |
| 1, 1, reasoning (Neon) | 8 | "Empty key" conflated with a table without a key | Partly valid | Summary rewritten; tables with no columns listed as not examined |
| 1, 1, reasoning (Neon) | 9 | Avro and Protocol Buffers grouped with named defaults; levels incomplete | Partly valid | Split into "named default" and "optional, empty or absent"; levels completed. The claim that it leaned on question 10: invalid, no counts or preference |
| 1, 1, reasoning (Neon) | 10 | The summary did not match the sections in several places | Partly valid | Each sub-point corrected (character set, case, key types, optional columns, declared and repeated, order, when checked); otel-8 as a counter-example invalid |
| 1, 1, reasoning (Neon) | 11 | Table and namespace name rules missed | Partly valid | BigQuery's table names and Paimon's path layout added; wider survey of empty names listed as not examined |
| 1, 1, reasoning (Neon) | 12 | Proposal 0094 described as having reversed 0028 | Partly valid | Reworded: not implemented, and about unquoted PromQL names |
| 1, 1, reasoning (Neon) | Suspicions | NaN and -0 in keys; BigQuery nullable keys; Hudi upstream; pull request 5092; case and redeclaration | One folded into 10, others not findings or out of scope | NaN and -0 listed as not examined; redeclaration left out of scope |
| 1, 1, triage aside | — | Two appendix pins pointed at `main` and `v21.12` | Valid | Pinned to `v1.63.0` and `v36.2` |
| 1, 2, sources (Astra) | 1 | SQLite's `WITHOUT ROWID` and `STRICT` tables make key columns required; they do not refuse the declaration | Valid | Moved to "Made required"; sqlite-9 to sqlite-12 quoted; the `INTEGER PRIMARY KEY` exception added |
| 1, 2, sources (Astra) | 2 | BigQuery has search indexes, so "no indexes" is wrong | Valid | Removed, with "multi-tenant" and "column storage", which no cited page supports |
| 1, 2, sources (Astra) | 3 | prom-17's lead-in gave the validation a time the source does not | Valid | Lead-in corrected |
| 1, 2, sources (Astra) | 4 | Pull request 2051's own reason was left out | Valid | Quoted as prom-28 |
| 1, 2, sources (Astra) | Suspicions | Seven JIRA quotations not opened; pull request 5092's comment | Not findings | The JIRA quotations were opened in round 1 and its re-run; the comment returns 404 and the file says it was not fetched |
| 1, 2, reasoning (Neon) | 1 | As sources 1 | Valid | Already resolved |
| 1, 2, reasoning (Neon) | 2 | "No key" contradicted itself: SQLite declares a kind apart from its key | Valid | sqlite-13 quoted; bullet rewritten. The specification's `kind` carried to the fit section |
| 1, 2, reasoning (Neon) | 3 | Whether added names share one set with the user's was not recorded per comparable | Partly valid | Facts added to C1, C2, C10, C11 and C12; the hand-over's envelope carried to the fit section |
| 1, 2, reasoning (Neon) | 4 | Constraints omitted in C1, C2, C7, C9 to C11 | Partly valid | PromQL quoting, per-measurement attributes and Paimon's field ids added; three sub-points invalid (already stated, or no source) |
| 1, 2, reasoning (Neon) | 5 | Stated reasons stretched: 0030, prom-17, pg-12, duck-3 | Valid | prom-29 and prom-30 quoted; C1's constraint rewritten; pg-12 described as how NaN is ordered; duck-3 extended |
| 1, 2, reasoning (Neon) | 6 | Summary mismatches and empty-name claims | Valid or partly valid | Each sub-point corrected; Iceberg's empty-name lookup located |
| 1, 2, reasoning (Neon) | 7 | Stated reasons missed: search path, Unicode in flux, Avro pass-through, reserved words, OpenTelemetry's unit | Valid | pg-17, pg-18, sqlite-14, sqlite-15 and avro-14 quoted; a reserved-words bullet; the unit's reason noted as not about names |
| 1, 2, reasoning (Neon) | 8 | Iceberg's `sameSchema`; tables with no columns; BigQuery flexible names; SQLite's key types | Partly valid | Added |
| 1, 2, reasoning (Neon) | Suspicions | DuckDB's "may contain anything"; ClickHouse key types; slot-replacing engines | One a finding, low | DuckDB reworded to its source; `ReplacingMergeTree` listed as not examined |
| 2, 1, sources (Astra) | 1 | C11's fit said the specification is silent on whether another kind may have a key; it says the key "is empty for every other kind" | Valid | Corrected, and that `DeclareTable` refuses nothing about the key |
| 2, 1, sources (Astra) | 2 | Summaries dropped the Inferred qualifier on SQLite's Unicode reason and on Iceberg's ids | Valid | Qualifiers carried into "Comparables that chose otherwise" and "What the findings bear on" |
| 2, 1, sources (Astra) | 3 | PostgreSQL's `json` called "compared as its exact text"; it has no ordinary comparison operators | Valid | `func-json.sgml` L85-L87 cited; C9 and its fit reworded |
| 2, 1, sources (Astra) | 4 | OpenTelemetry's fit took stream identity for instrument identity | Valid | Both identities stated (otel-5; `api.md` L192-L196) |
| 2, 1, sources (Astra) | 5 | Paimon's default merge engine presented as universal | Valid | C7 and its fit name the merge engines, `deduplicate` the default |
| 2, 1, sources (Astra) | 6 | PostgreSQL's other reasons for schemas left out, and OQ10's reasons narrowed to "several libraries" | Valid | pg-19 and pg-20 quoted; OQ10 summary reworded neutrally; pg-20's fit "not examined" |
| 2, 1, sources (Astra) | 7 | Timestamp said to be allowed wherever key types are listed | Valid | Timestamp given its own sentence; Protocol Buffers and OpenTelemetry named as having none |
| 2, 1, sources (Astra) | 8 | The strict reading of "justifies" does not follow from `CONTEXT.md`; "in each case" overstated | Partly valid | Strict reading is the maintainer's (ticket 15, 2026-11-25), now cited; the verdict sentence covers C4, C10, C11, C13, C14 separately |
| 2, 1, sources (Astra) | Suspicion | The comment pull request 5094 links was not checked | Partly valid (triage) | It returns 404; later comments read, quoted as otel-27, otel-28 and otel-29 (a stated reason for the narrow grammar) |
| 2, 1, sources (Astra) | Suspicions | Apache roles; a recommendation on OQ20 or OQ10; unsearched histories | Not findings | Roles already marked Unverified; no recommendation found; gaps already disclosed |
| 2, 1, reasoning (Neon) | 1 | C2's fit misread K3 as several exporters and did not face the added fields | Partly valid | Holds and Does not hold rewritten; an "Alike in one respect" line on `otel.` and the scope |
| 2, 1, reasoning (Neon) | 2 | C10's fit counted an undecided rule as "Holds"; `rowid` non sequitur; key differences missing | Partly valid | Required key columns moved to Does not hold; `rowid` corrected (`column_list.cpp` L38-L51); duplicate-key refusal added. ART types: invalid |
| 2, 1, reasoning (Neon) | 3 | Iceberg's inferred reason presented as stated | Valid | Already fixed by sources 2 |
| 2, 1, reasoning (Neon) | 4 | C11 misstated the key of other kinds; SQLite's differences missing | Partly valid | C11 as sources 1; K2 states the empty key; "non-empty" reworded; SQLite's duplicate refusal and rowid replacement added |
| 2, 1, reasoning (Neon) | 5 | C12's fit misread ch-6 and ch-7 and listed them under "Holds" | Valid | Holds reduced; Use quotes ch-6 and ch-7 as they read. A proposed "mask file" clause not applied: no source in the file states it |
| 2, 1, reasoning (Neon) | 6 | C8's fit said they lack typed declarations and keys, which was not examined | Valid | Rewritten "as far as was read" |
| 2, 1, reasoning (Neon) | 7 | The specification's attribute names treated as wire names; namespace and name dropped | Partly valid | Reworded to the specification's names, the receiver's depending on OQ15; namespace and name listed. Its `CONTEXT.md` evidence: invalid |
| 2, 1, reasoning (Neon) | 8 | Timestamp key types | Valid | As sources 7 |
| 2, 1, reasoning (Neon) | 9 | Avro's role caveat dropped; avro-14's case not faced | Partly valid | Caveat carried; avro-14's pass-through case faced in C3; the reporter's later proposal quoted as avro-15 |
| 2, 1, reasoning (Neon) | 10 | Flawed analogies or omitted differences in C1, C4, C6, C7, C9 | Partly valid | Each entry amended; pb-6, pb-7, delta-2, paimon-12, prom-22 and the schema reasons weighed; "schema hijacking" not in the file |
| 2, 1, reasoning (Neon) | 11 | OQ10 summary called the meter a required namespace | Valid | "Requires one and tolerates an empty one with no default (otel-16)" |
| 2, 1, reasoning (Neon) | 12 | prom-29, prom-30 and pg-16 restated loosely | Valid | Restated as the sources give them |
| 2, 1, reasoning (Neon) | Suspicion 1 | Protocol Buffers' underscore rule called unenforced | Valid (triage) | Enforced by default from Edition 2024, quoted as pb-11 |
| 2, 1, reasoning (Neon) | Suspicions 2, 3 | `SELECT *` and system columns; the reviewer's partial check | Not findings | — |
| 2, 2, sources (Astra) | 1 | client_golang does not check "the same suffixes" as client_python | Valid | Both suffix sets given (`registry.py` L83-L94, `registry.go` L856-L910); C1 and the research 15 table corrected |
| 2, 2, sources (Astra) | 2 | The exporters' collision paths run together: rewriting, added labels, reserved scope attributes | Valid | Each path stated per exporter, from `exporter.go` and `collector.go`; the "Merged or left out" summary narrowed |
| 2, 2, sources (Astra) | 3 | The fit said the specification leaves the hand-over's form to the collector; it is open question 15 | Valid | C1's fit and the collisions bearing reworded |
| 2, 2, sources (Astra) | Suspicion 1 | OpenTelemetry's Rust SDK can switch its name check off | Valid (triage) | "No switch" limited to the Go and Python SDKs; the Rust switch was added later, at the maintainer's request (see "The addition" below) |
| 2, 2, sources (Astra) | Suspicions 2, 3 | Apache roles; a recommendation on OQ20 or OQ10 | Not findings | Roles already Unverified; none found |
| 2, 2, reasoning (Neon) | 1 | C2's fit weighed only otel-18 | Partly valid | otel-17, otel-22, otel-23, otel-29 and Views weighed; "defeats transfer" for otel-22 an overreach |
| 2, 2, reasoning (Neon) | 2 | C5 put Iceberg's reason under "Holds" and left out SQL nulls and default values | Partly valid | ice-5 moved to Use; ice-11's SQL and ice-12's default values added to Does not hold |
| 2, 2, reasoning (Neon) | 3 | pg-20 "not examined" broke the claim that every stated reason was weighed | Valid | pg-20 weighed in C9 and under OQ10; the closing claim rescoped to the reasons a Use line weighs (also for 1, 5, 8 and 11) |
| 2, 2, reasoning (Neon) | 4 | C10's conditional clashed with `shares_slot_with`, left out table names and misread duck-3 | Partly valid | Conditional split out without the primary key; table names added (duck-1); duck-3 restated |
| 2, 2, reasoning (Neon) | 5 | "No stated reason was found" for C13 and C14 contradicted their sections | Valid | bq-8 and the `ObjectMapper.java` comment weighed; the closing sentence scoped |
| 2, 2, reasoning (Neon) | 6 | C7's fit for paimon-12 was circular | Valid | Restated through `ApplicationWrites` |
| 2, 2, reasoning (Neon) | 7 | Separate parties narrowed to libraries in one process | Partly valid | C4, C9 and OQ10 add tables meeting downstream, outside the specification; otel-18's wording stays |
| 2, 2, reasoning (Neon) | 8 | C1's fit left out the suffix check and prom-25 | Partly valid | prom-13 and prom-25 weighed |
| 2, 2, reasoning (Neon) | 9 | `DeclareTable` described as matching a redeclaration; two columns of one name not noted | Partly valid | Both rules described; the specification "does not say" whether two columns of one name are refused |
| 2, 2, reasoning (Neon) | 10 | The key-type summary dropped qualifiers and OpenTelemetry, and overstated bytes | Partly valid | Qualifiers and OpenTelemetry restored; bytes rescoped |
| 2, 2, reasoning (Neon) | 11 | C11 and C13 "Holds" held a non-constraint and a design choice; ch-4 and pg-15 missing | Partly valid | Moved or reworded; the prefix reasons added to the collisions bearing |
| 2, 2, reasoning (Neon) | 12 | Wrong line range for DuckDB's duplicate and key checks | Valid | `column_list.cpp` L18-L28 and L38-L51, `bind_create_table.cpp` L192-L208; a second range corrected beside it |
| 2, 2, reasoning (Neon) | Suspicions | The specification's pin; research 15's table; an exhaustive verbatim check | Invalid or out of scope | HEAD is `8e0b4d1`; the five rows match; the sources lens did the check |

**The addition, after the second key moment.** After the hand-back was first written, the maintainer chose to add OpenTelemetry's Rust SDK switch to the file, with one more review round on the addition only, as ticket 17 did for its addition. The Rust SDK was pinned at `opentelemetry_sdk-0.33.1`, its latest release on the read date. The round ran with the same reviewers, models and lenses; each reviewer had the diff against `ad9f07b` and was told that the rest had been reviewed at the key moments. The sources reviewer opened all three new quotations and found them verbatim. A fresh Claude Code subagent on Claude Opus 5.5 triaged the findings. It traced the switch's proposal and removal attempt through read-only `gh api`; the author fetched those pages again and checked the short quotations from them. The round's fixes were not reviewed again.

| Round, lens (model) | # | Finding | Verdict | Resolution |
| --- | --- | --- | --- | --- |
| A, sources (Astra) | 1 | The fit and the bearing dropped the stated reason's conditions: names users cannot *easily* change, whose back ends already accept them | Valid | The back-ends sentence quoted as otel-33; "cannot easily change" and the back-end condition carried into C2's fit and the bearing |
| A, reasoning (Neon) | 1 | The thread's dissent and the proposer's regret were left out | Partly valid | dashpole's objection quoted as otel-34; the "hacks" and the unmerged removal (opentelemetry-rust pull request 3517) added to C2's "Costs and dissent"; "opposed" added where the switch is listed |
| A, reasoning (Neon) | 2 | The fit left out the back-end condition, that the switch presupposes a name grammar, and that it is a Cargo feature | Partly valid | Back-end condition as sources 1; "no counterpart in today's specification" added; "for the whole build" added to the listing. The argument about this client's packaging: out of scope, it would sketch a design |
| A, reasoning (Neon) | 3 | The caveat that the switch's author was not checked was dropped downstream | Valid | Settled at its source: the speaker of otel-31 proposed it (opentelemetry-rust issue 2527) and anujnegi270 wrote it (pull request 2543) |
| A, reasoning (Neon) | 4 | The switch's scope and its complete bypass not faced | Partly valid | "An empty one included" added; the claims about namespaces, keys and added fields invalid, since the file makes none |
| A, reasoning (Neon) | 5 | otel-30 dropped the comment marker; "the later comments were read" incomplete | Valid | Marker restored, as the file's rule requires; the earlier comment named |
| A, reasoning (Neon) | Suspicions | The switch's origin and status; who opened pull request 5092; .NET | Checked, refuted, out of scope | As 3 and 1; cijothomas opened 5092; .NET not in C2's scope |

### Process notes

- **Survey subagents' report files.** The three survey subagents saved their fetched texts, but the harness refused their writes of a summary file, and they asked the author to write it for them. The author declined, as that would have done what the harness had refused, and read their saved texts and final reports instead.
- **Triage subagents' scratch files.** One triage subagent wrote two files in its own session scratchpad (a fetched page and an empty placeholder), against its instruction to write no file. Nothing was written to the worktree by any reviewer or triage subagent.
- **Quotations split.** Where a survey had joined passages that are apart in the source into one quotation, they are quoted separately.

### Open points

- **Pull request 5092, comment 4452823075**, which OpenTelemetry's pull request 5094 links for exempting View names, returns 404 from the GitHub API. The thread's later comments were read; why View names were exempt in the first place stays "No stated rationale found".
- **Apache roles.** JIRA records no role for the speakers quoted from AVRO-1022 and SPARK tickets; that Doug Cutting is an Avro committer, and the like, stays Unverified.
- **Not examined,** as the file lists under "Candidates not examined, or dropped" and in its sections: among others InfluxDB, Kafka and DynamoDB; Hudi's record keys; how Paimon, DuckDB and ClickHouse treat NaN and -0 in their keys; and some sources not fetched, such as mailing-list threads.
