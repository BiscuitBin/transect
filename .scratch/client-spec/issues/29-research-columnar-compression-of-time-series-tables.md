# 29: Research columnar compression of time series tables

**Status:** handed back on 2026-12-04: findings, added-fields analysis, format/pipeline comparison, host-process cost mapping, measurement follow-ups and bearing on open question 15 in the research file; nothing recommended, nothing measured, specification unedited; not pushed

**Blocked by:** None (can start immediately).

**External precondition:** Web research must be authorised in the session that picks this up.

**What to build:** The maintainer can see what the authors of columnar formats and engines say improves or harms compression, and how the fields this client adds to its rows behave under each, before anything about how time series rows are laid out or stored is decided. This ticket delivers findings. It recommends no format, encoding, sort order or layout, does not edit the specification and adds no code.

The maintainer wrote the idea down on 2026-12-02, in `notes.md` at the repository root, as text that was never committed and is no longer there, so the note is kept here, quoted in full, as written: "Especially for the time series tables, we should do some research and develop a good understanding of what can improve or harm column-oriented compression. Because especially for the time series, that's going to be something where if we can get really good compression, we can store a crap ton of data and potentially provide a lot of value for cheap."

Where this sits. Most of it is outside the specification, whose "Excludes" block lists "The collector's internals, publishing, projection and object storage" and "The on-disk form of the local databases, which is private to the client." What the specification does propose is what a row carries, and that bears on compression wherever it happens.

What the repository says today. Check each before relying on it:

- **A time series table appends rows** (`TableKind`, `time_series`), with typed columns, each required or optional (`TableDefinition`, `ColumnDefinition`).
- **What the client adds.** A hand-over carries the run id and `last_position` once per run. Beside each row's values it carries the table's namespace and name, the row's position, observed time, attribution and tenant (`surface HandOver`). The run id is a UUIDv7 (`uuid_v7`), a position comes from a counter that only increases within the run, and the observed time is the client's clock when the row was accepted (`Row`).
- **Formats are undecided.** The local databases' on-disk format is undecided, DuckDB is a leaning, and whether what is transmitted is what is on disk is open (`CONTEXT.md`, "Leanings, not decisions"). The form a hand-over is carried in is open question 15.
- **The brief.** `rough_ideas.md` names "Cheap, highly compressed logs and other high-volume rows" as a goal, says of a freshness of 5 to 15 minutes that it "Favors large, well-compressed files", and proposes prototype 2, "Drain to columnar", to measure "compression ratio on real log rows". No result from that prototype is recorded in the repository.
- **What earlier research touched.** `research/17-platform-facts.md`, P13: the OTel Arrow posts and OTEP 0156 on larger batches and a columnar layout compressing better, and at what cost. `research/01-who-stamps-a-rows-time.md`, T9: Loki's design document on ordering against cardinality. `research/12-hand-over-confirmation-and-purge.md`, C2: RFC 9562 on UUIDv7's time order. None of them surveyed compression.

What to investigate:

- **What helps and what harms**, as the authors of the formats and engines state it, each with its why: sort order and clustering; a column's cardinality; dictionary, run-length, delta, frame-of-reference and bit-packing encodings, and those made for floating-point and time values; general-purpose codecs layered on top; row-group, page and batch size; nulls and optional columns; long or high-entropy strings; nested and semi-structured types.
- **The fields this client adds.** How a UUIDv7 run id, which is one value for every row of a run and which a hand-over carries once per run, a position that only increases, an observed time, an attribution and an opaque tenant identifier each behave under those encodings. An attribution has three values, of which the rows of a tenant-free table carry one and the rows of a tenant-scoped table the other two. Then how what the specification says about order compares with the orders the sources say compress well: positions come from one counter for the whole run, across its tables and tenants; each table has a queue of its own; and the data writer takes its batches whenever it chooses.
- **How at-rest formats differ.** What DuckDB's native format, Parquet and other columnar formats each decide for the writer and what they leave to it, and what each format's authors say about time series. Compare. Choose none; DuckDB is cited as a leaning.
- **Where compression is decided.** Which of these choices a client could make, which belong to a collector that compacts, and which to the final store, as comparable pipelines divide them, and why. The specification excludes the collector's internals and object storage, so report this as what the findings bear on outside it.
- **What compression costs.** CPU and memory on the writing side, latency, and what it does to reads and to later compaction, as the sources state them. The client never harms the host application; say which costs would fall inside the host's process.

Where to start: `research/17-platform-facts.md`, P13. `research/01-who-stamps-a-rows-time.md`, T9. `rough_ideas.md`, the goals and prototype 2.

Related open questions: none on compression, at the time of writing. No open question in the specification and no entry on `docs/project/open-decisions.md` is about compression or a storage format, and this ticket invents none; check both before relying on that. Open question 15, the form a hand-over is carried in, is the nearest; say what the findings bear on for it, and do not resolve it.

**Research file:** `research/29-columnar-compression-of-time-series-tables.md`, created by the agent that works this ticket. `CONTEXT.md`'s table of research files lists it. Follow "Citing a comparable" in `CONTEXT.md`: a comparable justifies only with a reason its authors stated and an argument that the reason fits this client; otherwise it informs. A fit that rests on an Inferred step only informs.

**Adversarial review:** Follow `.scratch/client-spec/REVIEW.md` with the lenses for research, sources and reasoning, at two key moments: after the findings are drafted and before any fit verdict is written; and before hand-back. Questions to put to the reviewers:

1. Does each source say what the research file claims, and is every quotation verbatim? Is each "why" stated by the format's or engine's own authors?
2. Is a compression ratio, or a claim that one layout beats another, given as a finding where only a measurement on this client's data could show it? Is a vendor's benchmark reported as more than its author's claim?
3. Does each fit argument face the differences: positions that come from one counter for a whole run, across its tables and tenants, a queue for each table, a writer inside the host's process, and formats that are undecided?
4. Does the file recommend or imply a format, an encoding, a sort order or where compression should happen, or an answer to open question 15?

- [x] What helps and harms, the fields the client adds, how at-rest formats differ, where compression is decided and what it costs are each covered, each comparable with every field under "Citing a comparable" in `CONTEXT.md`
- [x] At least one comparable that chose otherwise, one that gives up compression for another end among them, is recorded with its why
- [x] Each claim only a measurement could settle is listed as a follow-up, with what would be measured and on what data; prototype 2 of `rough_ideas.md` is among them; none is measured here
- [x] DuckDB is cited as a leaning throughout, and the file says what the findings bear on for open question 15, does not resolve it, and recommends no format, encoding, sort order or layout
- [x] A "Hand-back" section appended to this ticket summarises the findings and points to the research file
- [x] The adversarial review ran at each key moment as `REVIEW.md` says, and the hand-back lists every finding with its verdict, its resolution and the reviewing model
- [x] No tracked file other than this ticket and its research file is changed, and no code is added

## Hand-back

The work is in `research/29-columnar-compression-of-time-series-tables.md`, beside the issues folder. This section summarises it. It recommends no format, encoding, sort order, layout or pipeline placement; edits no specification; resolves no open question; measures nothing locally; and adds no code.

### The maintainer's authorisations

Recorded verbatim from the session dialog on 2026-12-04T07:12Z (2026-12-03 local):

- **Web research.** Question: *"Ticket 29's external precondition is "Web research must be authorised in the session that picks this up." Do you authorise reading public web pages for this ticket (format specifications, engine documentation, papers, design documents, issue threads), by me, my research subagents and the agy and Codex reviewers that REVIEW.md requires to open every link? Nothing would be posted, filed or sent."* Answer: **"Authorise (Recommended)"** (*"Read-only web access for the author, research subagents and both reviewers, for ticket 29 only. The research file's opening block records your answer verbatim with today's date."*).
- **Baseline network recipe.** Question "Baseline": authorised **"Authorise initialize (Recommended)"** (`just initialize` run once on the cold worktree). Not authorised and not run: `just check-links-online`, pushing, opening a pull request.

### Findings

The research file surveys **20 comparables across five groups (A1–E4)**, read on 2026-12-04 (UTC) from 142 locally fetched primary sources recorded in `ai_tmp/client-spec-research/29/manifest.json`:

- **Group A (at-rest columnar formats):** Apache Parquet (`A1`, incl. Dremel & Lemire–Boytsov), DuckDB native *(leaning)* (`A2`, incl. Chimp, Patas, ALP/ALPrd, FSST/DICT_FSST, PFOR, Alex Monahan's sorting post), Apache ORC (`A3`).
- **Group B (columnar databases and analytical engines):** ClickHouse MergeTree (`B1`), TimescaleDB hypercore (`B2`), C-Store & Vertica (`B3`), BigQuery Capacitor (`B4`).
- **Group C (general-purpose compression codecs):** Zstandard (`C1`), LZ4 (`C2`), Snappy (`C3`).
- **Group D (pipelines that divide the compression choice):** Prometheus & Gorilla (`D1`), OpenTelemetry & OTel Arrow (`D2`), Grafana Loki (`D3`), Apache Kafka (`D4`), Apache Iceberg (`D5`), Grafana Tempo (`D6`).
- **Group E (comparables that chose otherwise):** Apache Arrow & IPC (`E1`), Lance (`E2`), BtrBlocks (`E3`), Vortex (`E4`).

Every comparable records `What it does`, `Stated why` (quoted with pinned URL, speaker and role), `Inferred why`, `No stated rationale found` (naming files and search terms), `Constraints` (deployment, guarantees, failure model, history), `Costs and dissent` (including dissenting comparables with stated whys), and `Fit` (in the 20-row Fit table). All **258 blockquotes across 112 sources** were verified by machine against the saved primary copies (`171 exact, 76 collapsed, 11 pdf-normalised, 0 missing, 0 errors`, with a negative control failing as required), and the field checker verified all 20 comparables with 0 errors (output saved in `ai_tmp/client-spec-research/29/final-checks.log`).

Summary of the ticket's five areas:

- **What helps and what harms:** Format and engine authors agree that row ordering (typically ascending cardinality leftmost, `B1.5–B1.8`, `B3.4`, `B3.8`, with BigQuery Capacitor illustrating width-weighted non-lexicographic reordering `B4.1–B4.4`), per-column lightweight encodings matching column distributions (Constant, RLE, Dictionary, Delta/FOR/PFOR, FSST/`DICT_FSST`, XOR vs ALP/ALPrd, Byte Stream Split), and sufficiently large row groups/stripes/batches (`A1.23`, `A2.31`, `B1.19`, `D4.1`, `D2.5`) govern ratio, while high-cardinality grouping starves batches (`B2.3–B2.4`, `D3.4–D3.6`), general-purpose codecs lose ratio on small inputs (`C1.3`, `A2.7`, `C2.6`, `C3.2`), and authors explicitly disagree on whether general-purpose codecs should be layered over lightweight encodings (`A2.6–A2.8`, `E3.1` vs `B1.2–B1.4`, `B1.22`; `E4.1–E4.2` ships both).
- **The fields this client adds (*Inferred; informs only*):** Separated into specification properties, encoding-author statements, and explicitly labelled *Inferred* applications:
  - `run.id` (UUIDv7, `String`, carried once per hand-over outside the per-row loop): single-value within one run locally (open question 6 leaves retention of prior runs' databases open); multi-value downstream where only the 48-bit millisecond prefix is ordered (`F1.1`, `B2.8`, `A2.20`, `D6.5`, `B1.7`).
  - `position` (single monotonic counter across all tables and tenants): strictly increasing in acceptance order per table, but with variable non-unit gaps from writes accepted by other tables and accepted rows later lost on a failed store (`lost_store_failed`), while removal of the oldest unconfirmed rows at open question 8's bound trims the front (settled, not modelled by the rules) and `lost_shutdown` discards the queued tail when `establish` ends; sorting leftmost on `tenant` or another dimension leaves `position` monotonic at most within each group and jumping backwards at group boundaries.
  - `observed_time` (UTC microseconds, non-decreasing within one process with repeats allowed): clusters tightly in arrival order (matching FOR `A2.13` and first-order delta `A1.6`/`A1.14`/`A3.2`) rather than fixed-interval delta-of-delta assumptions (`D1.1–D1.2`, `B2.13`, `B1.10`, though Gorilla handles irregular intervals less efficiently `D1.18`), and is 1,000× finer than Prometheus milliseconds (`D1.6`).
  - `attribution` (3-value enum: constant `untenanted` on tenant-free tables; 2-value on tenant-scoped tables): collapses as a single value on tenant-free tables and sits below ClickHouse's `LowCardinality` guidance and need not trip Parquet's fallback on tenant-scoped tables, conditional on batch size and writer policy (e.g., ORC's 0.8 distinct-to-non-null threshold on very small batches).
  - `tenant` (optional opaque string): all-NULL on tenant-free tables (`A1.2`, `A2.41`, `D2.11`); on tenant-scoped tables, unknown cardinality and byte structure govern dictionary fallback (`A1.5`, `B1.15`), batch starvation (`B2.4`, `D3.4–D3.5`), per-tenant RAM (`D2.4`), and FSST vs `zstd` (`A2.14`, `D6.5`).
  - `namespace` and `name` (exposed per offered row on `surface HandOver` as well as per `TableDefinition`): constant or structural if grouped per table (`A2.11`, `E3.3`, `D6.1`), low-cardinality string columns if interleaved (`A1.5`, `B1.15`).
  - `TakeBatch` sets no size floor, wait promise, single-table constraint or row order (`transect-client.allium`, lines 770–779), so arrival order within a table is an *Inferred* implementation choice rather than a specification guarantee.
- **How at-rest formats differ:** Compares Parquet (`A1`), DuckDB native *(leaning)* (`A2`), ORC (`A3`), Lance (`E2`), BtrBlocks (`E3`) and Vortex (`E4`) across container unit, what the format decides vs leaves to the writer, general-purpose codec layering, and what authors state about time series. Chooses none.
- **Where compression is decided:** Compares nine pipelines (`D1`–`D6`, `B1`, `B2`, `A2` *(leaning)*) across client/SDK, collector/broker and final store/compactor, separating stated rationales from *Inferred* mechanisms and unstated choices.
- **What compression costs and which costs fall inside the host's process:** Tracks both writer placements (`transect-client.allium` in-process thread vs `rough_ideas.md` separate process on the same instance) and maps seven host/instance-side costs (write/analysis CPU and queue-full risk, buffering/codec RAM and pod OOM leaning, local disk consumption under open question 8 and pod eviction leaning, shutdown drain under open question 26, push-time wire compression CPU, reading/decoding stored rows back for `HandOver`, and `PurgeRow` granularity plus `FailureCostsOneBatch` / `lost_shutdown` / `KilledProcessLosesUncounted` blast radius) against three downstream costs outside the host process.
- **Fit, follow-ups, and bearing:** Every comparable in the 20-row Fit table carries **`informs`** only and none **`justifies`**. Seven measurement follow-ups (starting with Prototype 2, "Drain to columnar", from `rough_ideas.md`) list what would be measured and on what data. No open question on compression or storage format exists in `docs/specs/transect-client.allium` or `docs/project/open-decisions.md`; the file reports five trade-offs bearing on **open question 15** (without answering it) and three boundaries outside the specification (local databases with DuckDB cited as a leaning, collector/object-storage compaction, and object-storage reader interoperability).

### Adversarial review

- **Authoring models:** Planning, baseline, spec reading and six parallel survey subagents ran in an earlier session on Claude Fable 5.2 / Claude Sonnet 5.5; primary-source fetching, findings drafting, Key Moments 1 and 2, constraints/fit/bearing synthesis and hand-back ran in this session on Antigravity (`agy`) **Gemini 4 Neon (High)**.
- **Reviewing models and lens assignment (separate from author and from each other):** Codex took the Sources lens because it has a built-in web search/retrieval tool; `agy` took the Reasoning lens because it has no URL-fetch tool beyond `curl`, and **`gemini-4-carbon-high`** was chosen over `gemini-4-neon-high` so the authoring model did not review its own work (per `REVIEW.md`).
  - *Sources lens (all 4 rounds):* Codex (`codex-cli 0.172.0`) with **`gpt-6-astra`** at default reasoning effort (`medium`), `--sandbox read-only --search`, run against scratch copies outside the worktree:
    - KM1 Round 1: session `01a24397-61c6-72b2-8fab-80fce2c09280` (reviewed `c890236`, fixes in `c6ffc9f`)
    - KM1 Round 2: session `01a243ee-378f-7b90-9dbb-fd0b60eebc85` (reviewed `c6ffc9f`, fixes in `89fa2b2`)
    - KM2 Round 1: session `01a24408-5093-77c2-9051-c53f133fa3d7` (reviewed `1647363`, fixes in `35e4ab8`)
    - KM2 Round 2: session `01a2442c-4ece-7f22-a4bb-928bf29238be` (reviewed `35e4ab8`, fixes in `d9f6414`)
  - *Reasoning lens (all 4 rounds):* `agy` `1.5.24` with **`gemini-4-carbon-high`** (chosen instead of `gemini-4-neon-high` so the authoring model did not review its own work, per `REVIEW.md`), `--mode plan --sandbox` with session-only `--settings` denying `write_file`, `edit_file` (and `run_command` in KM2), run against read-only scratch copies under `/tmp/ticket29-*-copy/` whose SHA-256 hashes were verified unchanged after every round:
    - KM1 Round 1: conversation `11483e82-18b4-4261-9bf7-cdbbf495e3d3` (805.9 s; reviewed `c890236`, fixes in `c6ffc9f`)
    - KM1 Round 2: conversation `79189c9e-773b-41f1-ad10-102812c049bd` (850.4 s; reviewed `c6ffc9f`, fixes in `89fa2b2`)
    - KM2 Round 1: conversation `34a18982-5443-46de-a069-4be3c0a734ac` (658.3 s; reviewed `1647363`, fixes in `35e4ab8`)
    - KM2 Round 2: conversation `ed619fe7-d05f-4ac5-badd-758e0e0f3050` (571.4 s; reviewed `35e4ab8`, fixes in `d9f6414`)
- **Preflights:** Codex `gpt-6-astra` confirmed model header and web read in `ai_tmp/client-spec-research/29/preflight/codex.out`; `agy` `gemini-4-carbon-high` confirmed model identity ("Gemini 4 Carbon"), curl fetch, and `write_file` denial in `ai_tmp/client-spec-research/29/preflight/agy-carbon.out` (conversation `78da09fb-cbf0-4ef6-9544-b8552e1b7977`).
- **Triage (3rd independent vendor/model):** Every finding from all four rounds was triaged read-only by **Claude Opus 5.5** (`claude-opus-5-5`), independent of both the author and both reviewers, verifying every contested claim directly against `ai_tmp/client-spec-research/29/text/` and the repository files.
- **Coverage:** Codex attempted the document's distinct source URLs and read all supplied repository files across all four rounds, verifying the sources it could load (including Parquet, DuckDB papers, C-Store/Vertica/Capacitor/Gorilla, RFCs, Prometheus, OTel, Kafka, Iceberg, Tempo, Arrow, Lance and BtrBlocks) and raising findings on them, but hit retrieval failures on several pinned GitHub and documentation pages across DuckDB, ClickHouse, TimescaleDB, Snappy, Loki, OTel Arrow, Tempo, Lance and Vortex. Per `REVIEW.md`, quotations on pages Codex could not open were not verified by an external reviewer; all 258 blockquotes across 112 sources were machine-checked by the author's script (`check_quotes.py`) against locally fetched pinned copies in `manifest.json`, and Claude Opus 5.5 verified every contested passage against those saved copies during triage. `agy` read the complete research file, ticket, `CONTEXT.md`, `transect-client.allium`, `rough_ideas.md` and `open-decisions.md` in full at KM2 (and spot-checked primary URLs via `curl` in KM1).
- **Uncommitted scratch files:** All manifests, saved sources, checker scripts, review prompts, outputs and triage records sit under `ai_tmp/client-spec-research/29/` and `ai_tmp/client-spec-review/29/` and are never committed.

**Every finding (58 findings across 4 rounds, plus unconfirmed suspicions).** Moment 1 is "1", round 1 "1"; S is Sources, R is Reasoning. All verdicts by Claude Opus 5.5.

| Moment, round, lens | # | Finding | Verdict | Resolution | Model |
| --- | --- | --- | --- | --- | --- |
| 1, 1, S | F1 | RFC 8878 8 MB window called a "cap" instead of a recommendation | Valid | Extended C1.7 verbatim; prose updated to recommendation | `gpt-6-astra` |
| 1, 1, S | F2 | Lance delta exclusion extended to mini-blocks without stated reason | Valid (narrower) | Separated full-zip transparency prohibition from mini-block table note | `gpt-6-astra` |
| 1, 1, S | F3 | Capacitor width-weighting rationale reversed ("shortening runs") | Valid | Reworded to shorter runs on wide strings being worth more than longer runs on narrow integers (B4.3) | `gpt-6-astra` |
| 1, 1, S | F4 | Prefix-compression limitation on UUIDs attributed to FSST | Valid | Fixed heading to separate FSST from prefix compression on UUIDs | `gpt-6-astra` |
| 1, 1, S | F5 | Claimed ticket omits `namespace` and `name` everywhere | Valid | Narrowed to "What to investigate" bullet (ticket line 18 names them) | `gpt-6-astra` |
| 1, 1, S | S3 | `parquet-java` dictionary fallback described as decided on first page only | Valid | Reworded to size check on every write and encoded-vs-raw check on first page after reset | `gpt-6-astra` |
| 1, 1, R | R1 | OTLP footnote [3] misread as why producer decides compression | Valid | Extended D2.2; narrowed to SIG defaults for technical constraints | `gemini-4-carbon-high` |
| 1, 1, R | R2 | Unstated/inferred rationales reported as stated (DuckDB, ClickHouse, Loki) | Valid (ClickHouse partly valid) | Aligned pipeline table and "chose otherwise" item 6 with stated vs *Inferred* vs no stated rationale; dropped ClickHouse from item 6 | `gemini-4-carbon-high` |
| 1, 1, R | R3 | DuckDB pipeline row mapped onto client tiers | Valid | Rewritten strictly as DuckDB embedded single-writer facts | `gemini-4-carbon-high` |
| 1, 1, R | R4 | Premature inference / unsupported claims in added-fields (`namespace`/`name`, `tenant`, `attribution`) | Valid | Removed layout conditional, fixed opaque-vs-random tenant wording, removed unsupported 1–2-bit bit-packing and `(2–3)` | `gemini-4-carbon-high` |
| 1, 1, R | R5 | Unstated or clipped rationales (A1 fallback, B2 UUIDv7, B1 async inserts, B3 WS) | Valid / partly valid | Noted no stated rationale for A1 fallback & B2 second half; extended/added B2.8, B1.21, B1.23, B3.3 | `gemini-4-carbon-high` |
| 1, 1, R | R6 | Unquoted rationales and figures across A1, A2, A3, C2, D1, D2, D3, D4, D6 | Valid | Added/extended verbatim quotes (A1.1, A1.23–A1.24, A2.13, A2.34–A2.35, A3.10, C2.7, D1.4, D1.17, D2.1, D2.6, D2.18, D3.11–D3.12, D4.1, D4.7, D6.7–D6.8); dropped hypothetical Kubernetes claim on D1.17 | `gemini-4-carbon-high` |
| 1, 1, R | R7 | Missing dissenting comparables or missing stated whys in Costs and dissent | Valid | Added cross-referenced dissenting comparables with cited whys across sections | `gemini-4-carbon-high` |
| 1, 1, R | R8 | Missing Constraints sub-fields (guarantees, failure model, history) | Valid | Added from saved texts or noted "not stated in the fetched files" per comparable | `gemini-4-carbon-high` |
| 1, 1, R | R9 | Unquoted figures/details (E3, FSST, PFOR, ORC, ALP, Lance, ClickHouse) | Valid | Added quotes (E3.5, A2.38–A2.40, A3.11, B1.24–B1.25); re-attributed ALP's 13 time-series datasets | `gemini-4-carbon-high` |
| 1, 1, R | R10 | Benchmark claims missing corpus/author-claim qualifiers | Valid | Qualified DuckDB 256 kB, ALPrd, Silesia, `tsdb#609`, OTel Arrow post; changed "showed" to "state" | `gemini-4-carbon-high` |
| 1, 1, R | R11 | `run.id` "once per run" over-read | Valid (line 1350) | Grounded in `surface HandOver` and open question 25 verbatim | `gemini-4-carbon-high` |
| 1, 1, R | R12 | "is derived from" clashes with spec's "Derived" marker | Valid | Replaced with "follows from"; cited `PositionsAreUniqueWithinARun` and `CONTEXT.md` worked examples | `gemini-4-carbon-high` |
| 1, 2, S | F1 | Vertica Database Designer sort-order choice called undocumented | Valid | Narrowed to §6.3's stated query-optimization + empirical encoding selection, noting only cross-query conflict resolution is out of scope | `gpt-6-astra` |
| 1, 2, S | F2 | Abadi 2006 rejection of Huffman/Arithmetic generalized to all heavyweight codecs | Valid | Restored decompression-optimized LZ context and narrowed rejection to Huffman/Arithmetic (B3.5) | `gpt-6-astra` |
| 1, 2, S | F3 | Lance full-zip transparency conflated with single-IOP | Valid | Restated as indexing values without decompressing neighbours (E2.2, E2.4); attributed E2.5 to Parquet | `gpt-6-astra` |
| 1, 2, S | F4 | Parquet random-access scan/RAM trade-off attributed to Lance | Valid | Re-attributed to Parquet; reported Lance's avoidance as authors' claim | `gpt-6-astra` |
| 1, 2, S | F5 | Capacitor "beats any lexicographic sort" dropped "for the given input" | Valid | Scoped to 7-row illustration; separated optimal from bounded approximation | `gpt-6-astra` |
| 1, 2, S | S1 | Tempo D6.4 preference presented as stated avoidance rationale | Valid | Reworded as preference without stated why in D6 and pipeline table | `gpt-6-astra` |
| 1, 2, R | R1 | Unquoted rationales under "Stated why" (6 parts: A1 fallback, Dremel, Patas/ALP, ORC Patched Base, D2.14, E1 Korn) | Valid | Moved A1 fallback to "What it does" and extended A1.13; added A1.25, A2.42–A2.44, E1.8; extended A2.27, A3.3, D2.14; moved ORC outlier inference to *Inferred* | `gemini-4-carbon-high` |
| 1, 2, R | R2 | "What" filed as "why" (A1, B1 TTL, D4 KIP-390, D6.4, D6.6) | Valid | Removed B1.25 from Stated why; recorded no stated why for D4.6, D6.4, D6.6 | `gemini-4-carbon-high` |
| 1, 2, R | R3 | Qualifiers dropped in pipeline/matrix tables (Prometheus, OTel, Loki, Iceberg, Dictionary, Constant) | Valid / partly valid | Appended *Inferred* / no-stated-rationale qualifiers; extended A2.18 and added A2.41 | `gemini-4-carbon-high` |
| 1, 2, R | R4 | Truncated BtrBlocks E3.4 quote | Valid | Extended E3.4 verbatim; narrowed scope to adapted Public BI subset (also runs TPC-H) | `gemini-4-carbon-high` |
| 1, 2, R | R5 | Observed-time bullet misstated Gorilla, TimescaleDB, Vertica | Valid | Added D1.18, B2.13, B3.10 and reworded bullet | `gemini-4-carbon-high` |
| 1, 2, R | R6 | Missing Constraints/Costs sub-fields (C1, A2 compat/WAL, A1 dissent whys, History) | Valid | Fixed A2 backward/forward compat and WAL note; added E3.6; completed C1, A1 dissent and history notes | `gemini-4-carbon-high` |
| 1, 2, R | R7 | Figures without corpus notes (A2.23, A2.28, D1.11, B1 thresholds) | Partly valid (B1 invalid) | Added unnamed-dataset notes for A2.23, A2.28, D1.11; left B1 cardinality cutoffs unchanged | `gemini-4-carbon-high` |
| 1, 2, R | R8 | Missing A2 settings, wrong B1 citation, quote label order, 13 scratch slugs | Valid | Added `force_compression`/`ROW_GROUP_SIZE` to A2; fixed B1.23 and ClickBench citation; fixed label order; replaced all 13 slugs with filenames/URLs | `gemini-4-carbon-high` |
| 1, 2, R | Suspicions | BtrBlocks E3.4 polarity; ORC A3.3 outlier rationale | Invalid / confirmed unstated | No inversion in E3.4 (extended under R4); ORC outlier moved to *Inferred* under R1 | `gemini-4-carbon-high` |
| 2, 1, S | F1 | Per-table FIFO ordering claimed as a specification guarantee | Valid | Reworded as *Inferred* oldest-first choice; `TakeBatch` sets no row order | `gpt-6-astra` |
| 2, 1, S | F2 | Parquet `DELTA_BINARY_PACKED` (INT32/INT64) cited for String `run.id` and enum `attribution` | Valid | Limited A1.7 to integer mapping (*Inferred*); added A1.5 dictionary for `run.id` | `gpt-6-astra` |
| 2, 1, S | F3 | Ingest work (ClickHouse, Tempo, Iceberg) wrongly placed in background compaction | Valid | Distinguished each system's actual ingest vs compaction split | `gpt-6-astra` |
| 2, 1, S | F4 | Parquet 512 MB–1 GB row groups called a spec conflict with host RAM | Valid | Noted README recommendation (not requirement), two-pass option, and absence of numeric RAM budget (*Inferred*) | `gpt-6-astra` |
| 2, 1, S | F5 | Unmeasured CPU/RAM saving stated as outcome for uncompressed local files | Valid | Scoped to codec CPU/scratch memory (unmeasured) and cited Loki D3.7–D3.9 memory counter-example | `gpt-6-astra` |
| 2, 1, S | F6 | Preliminary Remote Write 2.0 tests reported as demonstrated cost shift; PRW 1.0 compatibility omitted | Valid | Added quote D1.19; qualified D1.11–D1.12 as preliminary tests still to be repeated | `gpt-6-astra` |
| 2, 1, S | F7 | Prometheus compaction called "temporary disk doubling" | Valid | Reworded to source and compacted blocks coexisting on disk (`docs/storage.md`) | `gpt-6-astra` |
| 2, 1, S | F8 | Kafka credited with columnar schema overhead | Valid | Attributed columnar schema overhead to OTel Arrow alone | `gpt-6-astra` |
| 2, 1, S | S3 | Delta-of-delta wording implied Gorilla requires regular intervals | Valid | Clarified regular intervals optimize ratio while Gorilla still handles arbitrary intervals less efficiently (D1.18) | `gpt-6-astra` |
| 2, 1, R | R1 | Invented FIFO guarantee + uncited/unquoted DuckDB Monahan post | Partly valid (post was pinned) | F1 fixed FIFO; added pinned quote A2.45 and noted post is about zone-map pruning, not compression | `gemini-4-carbon-high` |
| 2, 1, R | R2 | Fit preamble and rows A1, D1, D2 omit Ticket Q3 differences | Partly valid | Added per-table queues, `TakeBatch`, and `rough_ideas.md` placement to preamble; updated A1, D1, D2 rows (blanket repetition across all 20 rows not required) | `gemini-4-carbon-high` |
| 2, 1, R | R3 | Misstatements in Fit rows A2, B2, B3 | Partly valid | Updated A2 (`ReplaceKeyedValue`/`PurgeRow`/OQ 8 conditionally), B2 (single-run `run.id` vs multi-run downstream), B3 (dropped B3.6 from Stated why; addressed B3.3 WS premise) | `gemini-4-carbon-high` |
| 2, 1, R | R4 | Ephemeral Kubernetes pods stated as fact; missing DuckDB *(leaning)* markers | Partly valid | Marked Kubernetes pods/ephemeral disk as leaning everywhere; restored `*(leaning)*` where DuckDB stands for client's writer | `gemini-4-carbon-high` |
| 2, 1, R | R5 | Added-field inaccuracies (`run.id` OQ 6 & String, `observed_time` first-order delta, `position` gap causes) | Valid | Added OQ 6, first-order delta (A1.6/A1.14/A3.2), and corrected gap causes | `gemini-4-carbon-high` |
| 2, 1, R | R6 | ClickHouse/Tempo ingest vs compaction and unlabelled B1.14 *Inferred* | Valid | Fully fixed by Sources F3 | `gemini-4-carbon-high` |
| 2, 1, R | R7 | Host-process costs merged writer placements and omitted `HandOver` decoding, `PurgeRow` granularity, batch loss | Partly valid | Separated placements on memory; added items 6 (`HandOver` local read/decode) and 7 (`PurgeRow`/OQ 8 granularity and batch loss) | `gemini-4-carbon-high` |
| 2, 1, R | R8 | Missing measurement follow-ups and leftover "Stage 5"/"Stage 7" scaffolding | Valid (float sub-item not required) | Replaced stage scaffolding; expanded Follow-ups 3 and 7 | `gemini-4-carbon-high` |
| 2, 1, R | Suspicions | Monahan post text; `research/17-platform-facts.md` eviction claim | Resolved | Post verified and quoted as A2.45; added "usually" and C5 citation on eviction | `gemini-4-carbon-high` |
| 2, 2, S | F1 | Tempo config-change restriction stated as blanket inability to compact | Valid | Reworded to compacting only with matching config (separate compaction groups, D6.6) | `gpt-6-astra` |
| 2, 2, S | F2 | Two `attribution` values claimed inside every dictionary threshold in every batch | Valid | Noted ClickHouse `< 10,000` and Parquet fallback vs ORC's 0.8 distinct-to-non-null threshold on very small batches | `gpt-6-astra` |
| 2, 2, S | F3 | C-Store fit row assumed local DBs hold no compressed read store | Valid | Reworded around `PrivateOnDiskForm` neither specifying nor measuring a WS/RS split | `gpt-6-astra` |
| 2, 2, S | Suspicions | A2.45 pinned revision; inaccessible pinned URLs; missing diff/earlier files; vendor benchmarks | Resolved | A2.45 verified in `manifest.json` (`abe8ff78`); C5 verified; only F2 overstated and was fixed | `gpt-6-astra` |
| 2, 2, R | R1 | Stale "await Key Moment 2" at line 7 and "Per the ticket and plan" at line 1458 | Valid | Updated `State of this file` for completed KM2 two-round review; dropped "Per the ticket and plan" | `gemini-4-carbon-high` |
| 2, 2, R | R2 | Local within-group order implied segment-wide `position` monotonicity; OQ 8 / `TakeBatch` gaps | Partly valid (R2.2(b) invalid) | Fixed to "monotonic at most within each group and jumping backwards at every group boundary"; noted OQ 8 settled/unmodelled removal | `gemini-4-carbon-high` |
| 2, 2, R | R3 | Fit preamble omitted "tenants"; A2, B1, B2, B3, D6 Fit-row overstatements | Partly valid | Added "tenants" to preamble; refined A2, B1, B2, B3, D6 rows (repeating all differences in all 20 rows not required) | `gemini-4-carbon-high` |
| 2, 2, R | R4 | OQ 15 item 1 attributed unstated rationale/wrong hop to Tempo D6.4 and omitted client-side decode | Valid | Noted D6.4 has no stated why and is server-side; added client-side decode when forms differ | `gemini-4-carbon-high` |
| 2, 2, R | R5 | Incomplete propagation of D1.19 and preliminary D1.11–D1.12; Loki D3.2 vs D3.11–D3.12 | Partly valid | Propagated preliminary qualifier and D1.19 to lines 1560, 1576, 1590, 1684, 1710; fixed Loki "recommends" with D3.11–D3.12 | `gemini-4-carbon-high` |
| 2, 2, R | R6 | OQ 26 unmodelled bound, `lost_shutdown` queue discard, container quota & wire-CPU placement slips | Partly valid | Clarified OQ 26 settled-not-modelled wait; added `lost_shutdown` & `rejected_queue_full` to item 7; marked pod quota as leaning and separated placements in item 5 | `gemini-4-carbon-high` |
| 2, 2, R | Suspicions | 13 `duckdb-web` file count & `time[- ]?series` in A2.45; C1.7 clipped "for interoperability" | Resolved | Confirmed 13 `duckdb-web` files (0 hits in A2.45) and RFC 8878 line 407 ("For improved interoperability") | `gemini-4-carbon-high` |

### Open points

- **Last-round and final-review fixes not reviewed again.** Key Moment 2 Round 2's fixes (`d9f6414`) and the final branch-review edits below were applied after the second adversarial round, as `REVIEW.md` caps each key moment at two rounds. Every blockquote, comparable field and neutrality check was re-run by script after those edits (`ai_tmp/client-spec-research/29/final-checks.log`).
- **Sources not opened by an external reviewer and unconfirmed comment attributions.** Codex could not retrieve several pinned GitHub/documentation pages across DuckDB (including A2.45's pinned GitHub revision, though its live post matched verbatim), ClickHouse, TimescaleDB, Snappy, Loki, OTel Arrow, Tempo, Lance and Vortex; their quotations rest on the author's locally fetched pinned copies in `manifest.json` and `check_quotes.py` rather than an independent fetch. Additionally, Codex flagged speaker attributions on Arrow `#15325` and OpenTelemetry `#3385` as unverified in KM1 Round 2, and the KM1 Round 2 triager noted it did not separately check those two comment attributions.
- **Nothing measured locally.** Every ratio, throughput, memory and latency trade-off in the file is another system's author-stated claim; settling any of them for Transect requires the seven measurement follow-ups (starting with Prototype 2 of `rough_ideas.md`).
- **Candidates not examined or dropped:** Meta Nimble (inspected and dropped), InfluxDB 3 / IOx, VictoriaMetrics, Grafana Mimir, Apache Pulsar / Redpanda, Elasticsearch / Lucene, FastLanes, ZXC, and third-party benchmarks ("Candidates not examined, or dropped").
- **Writer-placement discrepancy:** `docs/specs/transect-client.allium` (lines 1269–1270) places the data writer as an in-process thread, whereas `rough_ideas.md` (lines 23, 38) places it outside the worker processes on the same instance. Both placements are tracked without choosing between them.
- **Unresolved open questions untouched:** Open questions 6, 8, 15, 25 and 26 remain open in `docs/specs/transect-client.allium`; no open question or `docs/project/open-decisions.md` entry was added or closed.

### Final review

An independent final branch review on **Claude Opus 5.5** (`ai_tmp/client-spec-review/29/final-review-opus.md`) checked the branch diff, `AGENTS.md` / `review-change` invariants, hand-back accuracy, neutrality, KM2 Round 2 edits, and all seven acceptance boxes. It confirmed invariants, scope, neutrality, counts, commit hashes and session IDs, and raised 1 medium finding, 5 low findings and 4 nits—all applied before the final commit:

- **Medium (Sources coverage overstatement):** Narrowed the Coverage note above to state honestly which pinned sources Codex could not retrieve (noting quotation checks there rest on the author's script and saved copies), and added an Open point recording those unreached sources and the two unconfirmed GitHub comment attributions (`#15325`, `#3385`).
- **Low (lens assignment, `position` gap wording, dictionary thresholds, Loki `LZ4`, "passed" wording):** Added the reason Codex took Sources and `agy` took Reasoning; separated internal `lost_store_failed` gaps from front-trimming under open question 8 ("removal") and tail-discarding under `lost_shutdown` in both files; softened `attribution` summary wording in this hand-back to match line 1644; split Loki `D3.11` (speed) from `D3.12` (speed/ratio compromise) at line 1590; and changed "passed" to "went through" in the research file's opening block.
- **Nits:** Clarified "compacted output" coexisting with input blocks (lines 998, 1580), dropped uncited "local/" from Lance's SQL query-model contrast (line 1691), changed "ticket's summary" to "ticket's 'What to investigate'" (line 1458), and removed leftover stage-number wording from this hand-back.

### Gates and files

- **Baseline**, on the untouched worktree at `bf6deef7f4e648d9d6ee1749726257ea973776c6`:

  > All checks passed and the worktree is unchanged.

- **At hand-back**, on the committed worktree, `just check` ends `All checks passed and the worktree is unchanged.` and `git status --short` is empty.
- **Files changed on the branch (`bf6deef7f4e648d9d6ee1749726257ea973776c6..HEAD`):** this ticket (`.scratch/client-spec/issues/29-research-columnar-compression-of-time-series-tables.md`) and `.scratch/client-spec/research/29-columnar-compression-of-time-series-tables.md`. No other tracked file is changed, no code is added, nothing was pushed and no pull request was opened.
