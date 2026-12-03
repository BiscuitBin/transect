# 29: Research columnar compression of time series tables

**Status:** ready-for-agent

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

- [ ] What helps and harms, the fields the client adds, how at-rest formats differ, where compression is decided and what it costs are each covered, each comparable with every field under "Citing a comparable" in `CONTEXT.md`
- [ ] At least one comparable that chose otherwise, one that gives up compression for another end among them, is recorded with its why
- [ ] Each claim only a measurement could settle is listed as a follow-up, with what would be measured and on what data; prototype 2 of `rough_ideas.md` is among them; none is measured here
- [ ] DuckDB is cited as a leaning throughout, and the file says what the findings bear on for open question 15, does not resolve it, and recommends no format, encoding, sort order or layout
- [ ] A "Hand-back" section appended to this ticket summarises the findings and points to the research file
- [ ] The adversarial review ran at each key moment as `REVIEW.md` says, and the hand-back lists every finding with its verdict, its resolution and the reviewing model
- [ ] No tracked file other than this ticket and its research file is changed, and no code is added
