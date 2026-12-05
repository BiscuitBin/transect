# Research: columnar compression of time series tables

- **Ticket:** `issues/29-research-columnar-compression-of-time-series-tables.md`. Delivers findings on what the authors of columnar formats, engines, encodings, codecs and pipelines state improves or harms compression, how the fields this client adds to its rows behave under those encodings, how at-rest formats differ, where comparable pipelines divide the compression decision, and what compression costs. Recommends no format, encoding, sort order or layout, edits no specification, resolves no open question and adds no code.
- **Sources read:** on 2026-12-04 (UTC), using pinned repository tags and commits, IETF RFCs, open paper PDFs, dated vendor engineering posts and GitHub API responses resolved on 2026-12-03 and 2026-12-04 (UTC).
- **Web research authorisation:** authorised by the maintainer on 2026-12-04T07:12Z (2026-12-03 local) via dialog. Question "Web research": *"Ticket 29's external precondition is "Web research must be authorised in the session that picks this up." Do you authorise reading public web pages for this ticket (format specifications, engine documentation, papers, design documents, issue threads), by me, my research subagents and the agy and Codex reviewers that REVIEW.md requires to open every link? Nothing would be posted, filed or sent."* Option chosen: **"Authorise (Recommended)"** (*"Read-only web access for the author, research subagents and both reviewers, for ticket 29 only. The research file's opening block records your answer verbatim with today's date."*).
- **Network recipes:** `just initialize` was authorised once on the cold worktree in the same dialog (Question "Baseline", option **"Authorise initialize (Recommended)"**). Not authorised and not run: `just check-links-online`, pushing, opening a pull request.
- **State of this file:** The findings up to "Candidates not examined, or dropped" went through Key Moment 1 adversarial review in two rounds (Codex `gpt-6-astra` on the Sources lens; `agy` `gemini-4-carbon-high` on the Reasoning lens; Claude Opus 5.5 triage). This client's constraints, the *Inferred* application to the fields this client adds, the specification-order comparison, the fit table, host-process cost mapping, measurement follow-ups, and what the findings bear on (including open question 15) were written after Key Moment 1. The whole file then went through Key Moment 2 adversarial review in two rounds (Codex `gpt-6-astra` on the Sources lens; `agy` `gemini-4-carbon-high` on the Reasoning lens; Claude Opus 5.5 triage); the first round added A2.45 and D1.19 to the findings. The second round's fixes and the edits from a final branch review on Claude Opus 5.5 were not reviewed again, because two rounds is the limit. Nothing here recommends a format, encoding, sort order or placement, edits the specification or answers an open question.

## How the sources were checked

- **Survey and re-fetch.** Six survey agents gathered candidate primary leads across formats, engines, encodings, codecs, pipelines and systems that chose otherwise. Nothing is quoted from a survey report. Every cited primary source was fetched directly by the author into `ai_tmp/client-spec-research/29/` (raw GitHub files at release tags or commit hashes, `gh api` JSON bodies for GitHub issues, pull requests and individual comments, RFC `.txt` files, HTML pages stripped to plain text, and open paper PDFs extracted via Apple PDFKit), recorded with its UTC fetch timestamp, HTTP status, byte length and SHA-256 hash in `manifest.json`.
- **Release pins.** Latest release tags and default-branch documentation commits were resolved via `gh api` on 2026-12-03 and 2026-12-04 (UTC). Where an unreleased `master` document is cited alongside a stable release tag (ClickHouse `codec.mdx`), both pins are named explicitly.
- **Machine check of quotations.** Every blockquote in this file is preceded by a `Source:` line naming either a manifest URL or a backticked repository path, and is checked as a substring against the saved copy by `ai_tmp/client-spec-research/29/tools/check_quotes.py` (exact match, whitespace-collapsed match, or for PDFs only, Unicode NFKC plus line-end hyphen rejoin), together with a negative control that alters a matching quotation and asserts it goes missing. Every comparable section is checked for field presence under "Citing a comparable" (`CONTEXT.md`) by `ai_tmp/client-spec-research/29/tools/check_fields.py`.
- **Nothing is measured.** No database, file writer or codec is run locally. Every compression ratio, throughput figure or size comparison appears only as its author's stated claim on the corpus or workload that author names (or notes that the source names no dataset).
- **Absence claims.** Every claim that a project's documents say nothing about time series, UUID compressibility or sort-driven compression names the exact fetched files and search terms checked.
- **Speakers.** Official specifications and repository documentation are attributed to the project; named blog posts, papers and GitHub comments name the speaker and their role or GitHub `author_association` as fetched.

## What the repository says today

Checked against `docs/specs/transect-client.allium`, `rough_ideas.md`, `.scratch/client-spec/CONTEXT.md`, `docs/project/open-decisions.md` and the three earlier research files at branch point `bf6deef7f4e648d9d6ee1749726257ea973776c6`.

- **Scope boundary.** The proposed specification explicitly excludes downstream storage, hand-over transport form and local on-disk format:

  Source: `docs/specs/transect-client.allium` (lines 39-43)

  > -- Excludes
  > --   The collector's internals, publishing, projection and object storage.
  > --   How a hand-over is carried (open question 15); the client pushes it.
  > --   The on-disk form of the local databases, which is private
  > --   to the client.

  Source: `docs/specs/transect-client.allium` (lines 1290-1292)

  >     @guarantee PrivateOnDiskForm
  >         -- The on-disk form of the local databases is private to the client.
  >         -- What a hand-over transmits is a separate concern.

- **Time series tables and column types.** A time series table appends rows with typed, required or optional columns (`ColumnDefinition` lines 83-87; `TableDefinition` lines 95-102). There are seven column types, with no nested type, no integer or float width or precision stated, and `json` as the only semi-structured type:

  Source: `docs/specs/transect-client.allium` (line 116)

  > enum ColumnType { boolean | integer | float | text | bytes | timestamp | json }

  Source: `docs/specs/transect-client.allium` (line 125)

  > enum TableKind { time_series | keyed_state | snapshot_state }

- **What a hand-over carries.** `surface HandOver` exposes `run.id` (a UUIDv7, line 229) and `run.last_position`, each declared table's full definition (`namespace`, `name`, `kind`, `tenant_scope`, `columns`, `key`), and for each offered row: `namespace`, `name`, `position`, `observed_time`, `attribution`, `tenant` and `values`:

  Source: `docs/specs/transect-client.allium` (lines 1311-1328)

  >     exposes:
  >         run.id
  >         run.last_position
  >         for c in run.counters:
  >             c.table.definition.namespace
  >             c.table.definition.name
  >             c.table.definition.kind
  >             c.table.definition.tenant_scope
  >             c.table.definition.columns
  >             c.table.definition.key
  >         for row in run.offered_rows:
  >             row.counters.table.definition.namespace
  >             row.counters.table.definition.name
  >             row.position
  >             row.observed_time
  >             row.attribution
  >             row.tenant
  >             row.values

  The ticket's "What the client adds" names the table's namespace and name beside each row's values; its "What to investigate" bullet on the fields this client adds names five (run id, position, observed time, attribution, tenant) and not `namespace` and `name`. Both are present per offered row in `surface HandOver` above and are accounted for in the added-fields section below. The phrase "once per run" for `run.id` and `last_position` comes from open question 25 (line 1509), not from `surface HandOver`; `surface HandOver` is consistent, exposing both outside `for row in run.offered_rows`:

  Source: `docs/specs/transect-client.allium` (line 1509)

  > open question "25. Should a hand-over also carry the stored position? Without it a collector that is given last_position 9 and rows up to 6 cannot tell rows still waiting to be stored from rows lost, and a confirmation above the stored position is refused. Until decided, a hand-over carries only the run id and last_position once per run, as the maintainer confirmed."

- **Counter scope, batching and order.** That positions come from one counter for the whole run across all tables and tenants follows from `Run.last_position` (line 233) and `AcceptRow` (lines 705 and 714) and matches `PositionsAreUniqueWithinARun` (lines 1039–1043); in the worked hand-over examples, which the maintainer confirmed field by field, positions run across tables and tenants (`CONTEXT.md`, lines 181–195). Each table has its own queue (`TableCounters`, line 292). `TakeBatch` specifies no batch size upper bound, no timing promise, no row order and no single-table constraint; `offered_rows` is an unordered filtered set (line 255); and `StoreSupersededKeyedRow` notes that storage order may differ from position order:

  Source: `docs/specs/transect-client.allium` (lines 770-779)

  > -- The data writer takes queued rows of its run as one batch, whenever it
  > -- chooses: there is no promise on how long a row waits. It holds one batch
  > -- at a time, and takes none once establish has begun to end.
  > rule TakeBatch {
  >     when: DataWriterTakesBatch(writer, batch)
  >     requires: writer.status != stopped
  >     requires: writer.run.status = established
  >     requires: writer.run.in_hand_rows.count = 0
  >     requires: batch.count > 0
  >     requires: batch.all(r => r.run = writer.run and r.status = queued)

  Source: `docs/specs/transect-client.allium` (lines 1248-1254)

  >     @guarantee ClockNeverMovesBackwards
  >         -- The client's clock is the wall clock in UTC, in microseconds
  >         -- since the Unix epoch. Within one process it never moves
  >         -- backwards, whatever a reading is taken for: a reading earlier
  >         -- than the last one the process used is not used, and the last
  >         -- one is used again. A reading used again is neither counted nor
  >         -- logged. There is no ordering promise across processes.

  The worked hand-over examples in `CONTEXT.md` (lines 164-207) list rows by position and are illustrative, not normative.

- **Data writer placement discrepancy.** `transect-client.allium` (lines 1269-1270) describes the data writer as "the client's own thread" inside the host process, whereas `rough_ideas.md` (lines 23 and 38) places the queue and writer thread "outside the worker processes" on the application instance. Both are reported here without reconciling them.

- **Formats, leanings and open questions.** Searching `docs/specs/transect-client.allium` and `docs/project/open-decisions.md` for `compress|parquet|duckdb|columnar|on-disk|format` matches only the specification's own exclusion of the private on-disk form (lines 42 and 1291); no open question and no open decision addresses compression or a storage format. Open question 15 (line 1500, the eleventh open question in the file; its number is a stable label) asks:

  Source: `docs/specs/transect-client.allium` (line 1500)

  > open question "15. In what form is the hand-over carried? Settled: the client pushes it to the collector."

  DuckDB is recorded only as a leaning in `CONTEXT.md`:

  Source: `.scratch/client-spec/CONTEXT.md` (lines 87-88)

  > - **Storage engine.** DuckDB was named once as a possibility: "There can be only one writer process, Especially if we go with DuckDB." The local databases' on-disk format is undecided and is not yet an entry on any register.
  > - **What is transmitted.** "TBD on if the collector actually receives the files as they are represented on the disk or if there's some intermediary format. Transmission and local storage are different concerns. It may or may not end up being the same, but we'd like to keep our options open, probably."

- **Design brief and earlier research.** `rough_ideas.md` states the goal "Cheap, highly compressed logs" (line 13), notes that 5-to-15-minute freshness "Favors large, well-compressed files" (line 43), marks the local table format "not yet discussed" (line 64), and proposes prototype 2:

  Source: `rough_ideas.md` (line 71)

  > 2. **Drain to columnar.** Have the data writer drain the winning queue into local databases. Measure drain lag under load and compression ratio on real log rows.

  No result from prototype 2 exists in the repository. Earlier research files touched adjacent facts without surveying compression: `research/17-platform-facts.md` (P13, OTel Arrow posts and OTEP 0156), `research/01-who-stamps-a-rows-time.md` (T9, Loki ordering against cardinality, and a comment on OpenTelemetry PR 3385 re-fetched under D2 below), and `research/12-hand-over-confirmation-and-purge.md` (C2, RFC 9562 on UUIDv7).

## What helps and what harms compression: comparables

Comparables are grouped into five classes: at-rest columnar formats (A), engines that state rules about sort order and cardinality (B), general-purpose codecs (C), pipelines that divide the compression choice (D), and formats that explicitly chose otherwise (E). Encoding algorithms are not separate comparables; their authors' primary papers are cited under the format or engine that adopts them (Dremel and Lemire-Boytsov under A1 Parquet; Chimp, Patas, ALP, FSST and PFOR under A2 DuckDB; Gorilla under D1 Prometheus) and cross-referenced in the encoding matrix below.

## Group A: At-rest columnar formats

### A1. Apache Parquet (`apache-parquet-format-2.14.0`, `apache-parquet-1.18.2`, Dremel VLDB 2010)

Read 2026-12-04 (UTC). Sources: `apache/parquet-format` tag `apache-parquet-format-2.14.0`, `apache/parquet-java` tag `apache-parquet-1.18.2`, Melnik et al. (VLDB 2010, Dremel), Lemire & Boytsov (arXiv:1209.2137, cited by `Encodings.md` for `DELTA_BINARY_PACKED`).

**What it does.**

- Parquet stores data in column chunks grouped into row groups, and splits each column chunk into pages. Compression codecs and encodings are chosen per column (and applied per page). The format defines `PLAIN`, `RLE_DICTIONARY` (with fallback to `PLAIN`), `RLE` (run-length / bit-packing hybrid), `DELTA_BINARY_PACKED` (for `INT32`/`INT64`), `DELTA_LENGTH_BYTE_ARRAY`, `DELTA_BYTE_ARRAY`, `BYTE_STREAM_SPLIT` and `ALP` (Preview status in `2.14.0`), plus eight page-level codecs (`UNCOMPRESSED`, `SNAPPY`, `GZIP`, `LZO`, `BROTLI`, deprecated `LZ4`, `ZSTD`, `LZ4_RAW`).
- Nulls are represented in run-length-encoded definition levels (from Dremel) rather than stored in the data payload, and definition levels are omitted for required non-nested columns. Semi-structured `Variant` values can be shredded into typed Parquet subcolumns (`VariantShredding.md`).
- Row groups may record an optional `sorting_columns` list (`parquet.thrift`). The specification recommends 512 MB–1 GB row groups and 8 KB pages, whereas `parquet-java` `1.18.2` defaults to 128 MB row groups (`parquet.block.size`), 1 MB data pages (`parquet.page.size`), 1 MB dictionary pages (`parquet.dictionary.page.size`), and writer version `PARQUET_1_0` (under which `DefaultV1ValuesWriterFactory` falls back from dictionary to `PLAIN`, whereas `DefaultV2ValuesWriterFactory` falls back to `DELTA_BINARY_PACKED` for integers and `DELTA_BYTE_ARRAY` for binaries; `BYTE_STREAM_SPLIT` is off by default). In `FallbackValuesWriter.java`, `parquet-java` falls back when `isCompressionSatisfying(rawDataByteSize, bytes.size())` fails on the first page after a dictionary reset, and checks `shouldFallBack()` after every value written.

Source: https://github.com/apache/parquet-format/blob/apache-parquet-format-2.14.0/README.md (A1.1–A1.4, A1.23)

> Parquet is built to support very efficient compression and encoding schemes. Multiple projects have demonstrated the performance impact of applying the right compression and encoding scheme to the data. Parquet allows compression schemes to be specified on a per-column level, and is future-proofed to allow adding more encodings as they are invented and implemented.

> Nullity is encoded in the definition levels (which is run-length encoded).  NULL values are not encoded in the data.  For example, in a non-nested schema, a column with 1000 NULLs would be encoded with run-length encoding (0, 1000 times) for the definition levels and nothing else.

> Larger groups also require more buffering in the write path (or a two pass write).  We recommend large row groups (512MB - 1GB).

> We recommend 8KB for page sizes.

> Larger row groups allow for larger column chunks which makes it possible to do larger sequential IO.  Larger groups also require more buffering in the write path (or a two pass write).  We recommend large row groups (512MB - 1GB). Since an entire row group might need to be read, we want it to completely fit on one HDFS block.

> Data pages should be considered indivisible so smaller data pages allow for more fine-grained reading (e.g. single row lookup).  Larger page sizes incur less space overhead (less page headers) and potentially less parsing overhead (processing headers).

Source: https://github.com/apache/parquet-format/blob/apache-parquet-format-2.14.0/Encodings.md (A1.5–A1.10, A1.24; A1.8 and A1.24 are `DELTA_LENGTH_BYTE_ARRAY`, A1.9 is `DELTA_BYTE_ARRAY`)

> If the dictionary grows too big, whether in size or number of distinct values, the encoding will fall back to the plain encoding.

> Having multiple blocks allows us to adapt to changes in the data by changing the frame of reference (the min delta) which can result in smaller values after the subtraction which, again, means we can store them with a lower bit width.

> The delta encoding algorithm described above stores a bit width per miniblock and is less sensitive to variations in the size of encoded integers. It is also somewhat doing RLE encoding as a block containing all the same values will be bit packed to a zero bit width thus being only a header.

> This encoding is always preferred over PLAIN for byte array columns.

> The expected savings is from the cost of encoding the lengths and possibly better compression in the data (it is no longer interleaved with the lengths).

> This is also known as incremental encoding or front compression: for each element in a sequence of strings, store the prefix length of the previous entry plus the suffix.

> This encoding does not reduce the size of the data but can lead to a significantly better compression ratio and speed when a compression algorithm is used afterwards.

Source: https://github.com/apache/parquet-format/blob/apache-parquet-format-2.14.0/Compression.md (A1.11)

> The Parquet format supports several compression codecs covering different areas in the compression ratio / processing cost spectrum.

Source: https://github.com/apache/parquet-format/blob/apache-parquet-format-2.14.0/src/main/thrift/parquet.thrift (A1.12)

>   /** If set, specifies a sort ordering of the rows in this RowGroup.
>    * The sorting columns can be a subset of all the columns.
>    */
>   4: optional list<SortingColumn> sorting_columns

Source: https://github.com/apache/parquet-java/blob/apache-parquet-1.18.2/parquet-column/src/main/java/org/apache/parquet/column/values/fallback/FallbackValuesWriter.java (A1.13)

>     if (!fellBackAlready && firstPage) {
>       // we use the first page to decide if we're going to use this encoding
>       BytesInput bytes = initialWriter.getBytes();
>       if (!initialWriter.isCompressionSatisfying(rawDataByteSize, bytes.size())) {
>         fallBack();
>       }

>     if (!fellBackAlready && initialWriter.shouldFallBack()) {
>       fallBack();
>     }

**Stated why.**

- *Per-column encodings and codecs (Parquet project).* The specification states that multiple projects demonstrated the performance impact of applying the right encoding and compression scheme to the data (A1.1) and offers codecs across a ratio/CPU spectrum (A1.11). For `DELTA_LENGTH_BYTE_ARRAY` (A1.8), expected savings come from encoding lengths and separating them from byte payloads (A1.24). For `BYTE_STREAM_SPLIT`, the stated reason is explicitly to prepare bytes for a downstream general-purpose codec (A1.10).
- *Delta frame of reference (Parquet project; Lemire & Boytsov).* Splitting deltas into blocks lets the minimum-delta frame of reference adapt to local shifts in value range, and identical values collapse to zero bit width (A1.6, A1.7). Lemire & Boytsov state why differential coding works on sorted integers and why it hurts random access:

  Source: https://arxiv.org/pdf/1209.2137 (A1.14–A1.15)

  > The differences (or deltas) are non-negative integers that are typically much smaller than the original integers. Therefore, they can be compressed more efficiently.

  > A possible downside of differential coding is that random access to an integer located at a given index may require summing up several deltas: if needed, we can alleviate this problem by partitioning large arrays into smaller ones.

- *Nested levels and Variant shredding (Dremel authors; Parquet project).* Dremel uses integer definition levels rather than is-null bits so a leaf column carries its parents' occurrence information, and does not store levels for always-defined values (A1.25, A1.16); Parquet adds Variant shredding for partially homogeneous semi-structured fields:

  Source: https://www.vldb.org/pvldb/vol3/R29.pdf (A1.25, A1.16)

  > We use integer definition levels as opposed to is-null bits so that the data for a leaf field (e.g., Name.Language.Country) contains the information about the occurrences of its parent fields;

  > Definition levels are not stored for values that are always defined.

  Source: https://github.com/apache/parquet-format/blob/apache-parquet-format-2.14.0/VariantShredding.md (A1.17)

  > Since data is often partially homogeneous, it can be beneficial to extract certain fields into separate Parquet columns to further improve performance. This process is called **shredding**.
  >
  > Shredding enables the use of Parquet's columnar representation for more compact data encoding, column statistics for data skipping, and partial projections.

- *Page and row group sizing (Parquet project; `parquet-java` maintainers).* The format spec justifies large row groups by sequential I/O and HDFS block alignment and small pages by fine-grained single-row lookups (A1.23), whereas `parquet-java` ties page size directly to compression ratio and ZSTD level to write time:

  Source: https://github.com/apache/parquet-java/blob/apache-parquet-1.18.2/parquet-hadoop/README.md (A1.18–A1.20)

  > Note that larger values of row group size will improve the IO when reading but consume more memory when writing

  > If this value is too small, the compression will deteriorate.

  > Generally the higher compression level, the higher compression ratio can be achieved, but the writing time will be longer.

- *Sort order (Parquet project).* The specification ties `sorting_columns` to page-index lookup and compact boundary indexes, not to compression:

  Source: https://github.com/apache/parquet-format/blob/apache-parquet-format-2.14.0/PageIndex.md (A1.21)

  > Index pages for sorted columns use minimal storage by storing only the boundary elements between pages.

**Inferred why.** That `parquet-java` defaults to 1 MB pages rather than the format specification's 8 KB recommendation aligns with its own warning that small pages degrade compression (A1.19), though no passage explicitly reconciles the two numbers (*Inferred*).

**No stated rationale found.**
- *Time series:* Searching all eight fetched `parquet-format` `2.14.0` files (`README.md`, `Encodings.md`, `Compression.md`, `LogicalTypes.md`, `parquet.thrift`, `VariantShredding.md`, `VariantEncoding.md`, `PageIndex.md`) for `time[- ]?series` returned 0 hits. The only time-series request found on GitHub (`apache/parquet-format#401`, filed by user Frank Dai, not a maintainer ruling) asked for Gorilla float encoding; Parquet instead added `ALP` in Preview.
- *Sort order for compression:* Searching `README.md`, `Encodings.md`, `Compression.md` and `PageIndex.md` found no statement linking row sort order to improved compression ratio.
- *Codec choice and dictionary fallback:* `Compression.md` lists eight codecs without guidance on when a codec stops helping after dictionary or delta encoding, and neither `Encodings.md` nor `FallbackValuesWriter.java` states why dictionary encoding falls back.

**Constraints.** Designed as a cross-engine analytical interchange format originating in the Hadoop/HDFS ecosystem (large sequential scans, write-once immutable files, footer metadata written last; errors while writing the footer corrupt the file while smaller row groups limit single-page corruption, `README.md`). History: original `LZ4` codec deprecated for undocumented Hadoop framing and replaced by `LZ4_RAW`. Because independent engines read the same files, writer defaults lag behind the specification (see also A2 on DuckDB's Parquet writer). Guarantees/failure model beyond page/footer corruption: not stated in the fetched specification files.

**Costs and dissent.**
- Large row groups increase write-side RAM buffering (A1.3, A1.18) and reduce corruption resilience (`README.md`: "The file will be more resilient to corruption with smaller row groups").
- `parquet-java` cannot even know inside `DefaultV2ValuesWriterFactory` whether a column has a codec enabled when deciding on `BYTE_STREAM_SPLIT`:

  Source: https://github.com/apache/parquet-java/blob/apache-parquet-1.18.2/parquet-column/src/main/java/org/apache/parquet/column/values/factory/DefaultV2ValuesWriterFactory.java (A1.22)

  >     // TODO:
  >     //  Ideally we should only enable BYTE_STREAM_SPLIT if compression is enabled for a column.
  >     //  However, this information is not available here.

- The original `LZ4` codec was deprecated for interoperability failure caused by undocumented Hadoop framing (`Compression.md`: "an additional undocumented framing scheme"), replaced by `LZ4_RAW`.
- *Dissenting comparables:* Lance (E2.1) abolishes row groups because its authors state small row groups create "runt pages" on cloud storage while large ones require excessive writer RAM, and BtrBlocks (E3.1, E3.6) rejects Parquet's static dictionary-first/bit-packing heuristics as unable to exploit a dataset's compression potential and omits general-purpose codecs on top of encodings because its authors found them inefficient to decompress.

---

### A2. DuckDB native storage format *(cited as a leaning)* (`v2.0.1`, `duckdb-web` `abe8ff78d5`, Chimp VLDB 2022, ALP SIGMOD 2024, FSST VLDB 2020, PFOR CWI 2005)

Read 2026-12-04 (UTC). DuckDB is cited here as a leaning of the maintainer's (`CONTEXT.md`, "Leanings, not decisions"), not as a decided storage engine. Sources: `duckdb/duckdb` tag `v2.0.1`, `duckdb/duckdb-web` commit `abe8ff78d5d4f9f26c48188f4ad0c62dec08b569`, PR `#5044`, plus the primary papers DuckDB cites for its encodings (Liakos et al., VLDB 2022; Afroozeh, Kuffo & Boncz, SIGMOD 2024; Boncz, Neumann & Leis, VLDB 2020; Zukowski et al., CWI 2005).

**What it does.**

- DuckDB splits persistent tables into row groups of `DEFAULT_ROW_GROUP_SIZE = 122880` rows (`storage_info.hpp`) stored in fixed-size 256 KiB blocks (`DEFAULT_BLOCK_ALLOC_SIZE = 262144`). Compression is applied only to persistent databases at `CHECKPOINT` (triggered automatically when the WAL reaches `checkpoint_threshold`, default 16 MiB), and is off for in-memory instances by default (`internals/storage.md`, `checkpoint.md`).
- During checkpointing, `ColumnDataCheckpointer::DetectBestCompressionMethod` runs a two-pass analyze-then-compress loop over every column segment, picking whichever candidate returns the lowest estimated compressed size from `final_analyze` (`column_data_checkpointer.cpp`; a user may override selection with `force_compression`, and `ATTACH` accepts `ROW_GROUP_SIZE`, documented in `how_to_tune_workloads.md` with the same trade-offs as Parquet).
- Active schemes in `v2.0.1` (`compression_type.cpp`, `bitpacking.cpp`, `zstd.cpp`, `storage.md`): `Constant`, `RLE`, `BitPacking` (which internally selects `CONSTANT`, `CONSTANT_DELTA`, `DELTA_FOR` or `FOR` per 1,024-value group by comparing bit widths), `Dictionary`, `FSST`, `DICT_FSST` (added in 1.3.0 and enabled by default in the v2.0.0 storage format), `ALP` and `ALPRD` (added in 0.10.0, replacing `Chimp` and `Patas`, which `compression_type.cpp` marks deprecated / phased out), `Roaring` (for validity masks), and `ZSTD` (added in 1.2.0, considered automatically only for strings averaging over 4,096 characters via a 1000× penalty below the threshold in `zstd.cpp`).
- When exporting Parquet, DuckDB defaults to Snappy and `PARQUET_VERSION v1`, omitting `DELTA_BINARY_PACKED`, `DELTA_LENGTH_BYTE_ARRAY` and `BYTE_STREAM_SPLIT` unless the user opts into `PARQUET_VERSION v2`.

Source: https://github.com/duckdb/duckdb/blob/v2.0.1/src/storage/table/column_data_checkpointer.cpp (A2.1)

> 			// now that we have passed over all the data, we need to figure out the best method
> 			// we do this using the final_analyze method
> 			auto score = function->final_analyze(*state);

Source: https://github.com/duckdb/duckdb/blob/v2.0.1/src/common/enums/compression_type.cpp (A2.2)

> 	// compression method is deprecated (e.g. chimp and patas)

Source: https://github.com/duckdb/duckdb/blob/v2.0.1/src/storage/compression/bitpacking.cpp (A2.3)

> 			// Check if delta has benefit
> 			auto delta_required_bitwidth =
> 			    BitpackingPrimitives::MinimumBitWidth<T, false>(static_cast<T>(min_max_delta_diff));

Source: https://github.com/duckdb/duckdb/blob/v2.0.1/src/storage/compression/zstd.cpp (A2.4)

> 		// set a high penalty if we are below the threshold - this still allows ZSTD to be forced
> 		// but makes it very unlikely to be chosen automatically

Source: https://github.com/duckdb/duckdb-web/blob/abe8ff78d5d4f9f26c48188f4ad0c62dec08b569/_posts/2025-02-05-announcing-duckdb-120.md (A2.5)

> Columns can now be compressed with Zstd compression, which is suitable for bigger strings. By default, this compression is only considered for strings longer than 4096 characters, but this can be changed with the `zstd_min_string_length` setting.

**Stated why.**

- *Lightweight encodings over general-purpose codecs (Mark Raasveldt, DuckDB core developer, 2022 post; Zukowski et al., PFOR).* Raasveldt states three reasons DuckDB originally rejected general-purpose codecs: CPU cost when data sits in RAM, black-box bitstreams that prevent execution-time optimizations and exact block filling, and the minimum block size needed for ratio (~256 kB) hurting single-row reads. Zukowski et al. state the matching I/O-vs-CPU criterion for PFOR:

  Source: https://github.com/duckdb/duckdb-web/blob/abe8ff78d5d4f9f26c48188f4ad0c62dec08b569/_posts/2022-10-28-lightweight-compression.md (in quote order: A2.6, A2.34, A2.7, A2.8, A2.35, A2.9, A2.10, A2.11, A2.41, A2.12, A2.13, A2.14)

  > The downside of general-purpose compression is that (de)compression is generally expensive. While this does not matter if we are reading and writing from a hard disk or over a slow internet connection, the speed of (de)compression can become a bottleneck when data is stored in RAM.

  > Another downside is that these libraries operate as a _black box_. They operate on streams of bits, and do not reveal information of their internal state to the user. While that is not a problem if you are only looking to decrease the size of your data, it prevents the system from taking advantage of the patterns found by the compression algorithm during execution.

  > Finally, general-purpose compression algorithms work better when compressing large chunks of data. As illustrated in the table below, compression ratios suffer significantly when compressing small amounts of data. To achieve a good compression ratio, blocks of at least **256 kB** must be used.

  > With a block size of 256 kB, fetching a single row could require decompressing multiple megabytes of data.

  > Lightweight compression algorithms also provide us with more fine-grained control over the compression process. This is especially relevant for us as DuckDB's file format uses fixed-size blocks in order to avoid fragmentation for workloads involving deletes and updates. The fine-grained control allows us to fill these blocks more effectively, and avoid having to guess how much compressed data will fit into a buffer.

  > On the flip side, these algorithms are ineffective if the specific patterns they are designed for do not occur in the data. As a result, individually, these lightweight compression algorithms are no replacement for general-purpose algorithms. Instead, multiple specialized algorithms must be combined in order to capture many different common patterns in data sets.

  > While this approach requires two passes over the data within a segment, this does not incur a significant cost, as the amount of data stored in one segment is generally small enough to fit in the CPU caches. A sampling approach for the analyze step could also be considered, but in general we value choosing the best compression algorithm and reducing file size over a minor increase in compression speed.

  > Constant encoding is used when every single value in a column segment is the same value. In that case, we store only that single value.

  > Columns might be filled with `NULL` values, or have values that rarely change (such as e.g., a `year` column in a stream of sensor data).

  > RLE is powerful when there are many repeating values in the data. This might occur when data is sorted or partitioned on a particular attribute. It is also useful for columns that have many missing (`NULL`) values.

  > While this might not seem particularly useful at a first glance, it is very powerful when storing dates and timestamps. That is because dates and timestamps are stored as Unix Timestamps in DuckDB, i.e., the offset since `1970-01-01` in either days (for dates) or microseconds (for timestamps). When we have a set of date or timestamp values, the absolute numbers might be very high, but the numbers are all very close together. By applying a frame before bit packing, we can often improve our compression ratio tremendously.

  > This is effective when storing strings that are themselves unique, but have a lot of repetition within the strings, such as URLs or e-mail addresses.

  Source: https://ir.cwi.nl/pub/10892/10892D.pdf (A2.15–A2.16, A2.38)

  > (compared with compression that minimizes storage size), such that decompression bandwidth clearly outruns I/O bandwidth, and CPU-bound queries do not suffer too great a setback by additional decompression cost.

  > bits, and is thus vulnerable to outliers if the data (i.e. value) distribution is skewed. In contrast, our new PFOR stores outliers as exceptions, such that the [maxcoded, mincoded] range is strongly reduced.

  > only the range between 0-30% exceptions is relevant for compression purposes

- *Why `DICT_FSST` (DuckDB 1.3.0 release post, project).* Combining dictionary encoding with FSST handles real-world blocks where some strings repeat and others share substrings:

  Source: https://github.com/duckdb/duckdb-web/blob/abe8ff78d5d4f9f26c48188f4ad0c62dec08b569/_posts/2025-05-21-announcing-duckdb-130.md (A2.17)

  > However, we observed a lot of real-world data where part of the block would benefit from dictionary encoding, and another part would benefit from FSST. FSST does not by default duplicate-eliminate strings. This release [combines both methods](https://github.com/duckdb/duckdb/pull/15637) into a new compression method, `DICT_FFST`. This *first* runs dictionary encoding and *then* compresses the dictionary using FSST.

- *Why FSST works on short strings and fails on large JSON/XML, and why prefix compression fails on UUIDs (Boncz, Neumann & Leis, VLDB 2020).* The FSST authors state why general codecs and plain dictionaries fail on short strings (generally under 200 bytes), why prefix compression fails on UUIDs, and why on the Silesia corpus FSST is 25% worse than LZ4 on binaries and 2–2.5× worse on large XML/JSON files, arguing composite JSON belongs in a typed layout rather than a string column:

  Source: https://www.vldb.org/pvldb/vol13/p2649-boncz.pdf (in quote order: A2.39, A2.18, A2.19, A2.20, A2.21)

  > Most strings stored in databases are fairly small – generally less than 200 bytes and often less than 30 bytes per string.

  > needs fully repeating strings to reduce size, and thus does not benefit when strings are similar but not equal. Also, many systems apply dictionary compression on chunks that are smaller than the whole relation (e.g. row groups or data blocks), which may limit its effectiveness further.

  > require input sizes on the order of several kilobytes for good compression factors (cf. Section 6.1).

  > mon string data sets (e.g., UUIDs) do not have long shared prefixes, which makes this scheme ineffective.

  > but is 25% worse on the binaries, on average. While we think binary files are not relevant for FSST, its compression ratio on large XML and JSON files, which are relevant, is 2-2.5x worse than LZ4. However, we think database systems should store these composite values not as simple strings, but in a specialized type that allows query

- *Why ALP replaced Chimp and Patas (Liakos et al., VLDB 2022; `Tishj` [MEMBER], PR `#5044`; DuckDB 0.6.0 & 0.10.0 release posts; Afroozeh, Kuffo & Boncz, SIGMOD 2024).* Chimp's authors state that Gorilla's 6-bit trailing-zero field often costs more than it saves on non-identical floats (A2.22); Patas trades slight compression ratio for byte-aligned decompression speed (A2.23, A2.42, A2.43); ALP's authors state why Delta/FOR break on IEEE 754 floats (rounding, A2.24) and introduce a vectorized encoding over 1,024-value arrays (A2.44, A2.27), evaluating 30 datasets (13 time-series, 17 classical database, A2.40) to argue converting decimal-origin doubles to integers gives faster, tighter compression, while `ALPrd` reaches at most ~1.2× on true high-precision doubles (A2.36) and repeated values may benefit from dictionary or RLE before ALP (A2.37):

  Source: https://www.vldb.org/pvldb/vol15/p3058-liakos.pdf (A2.22)

  > with very high probability the resulting values have less than six trailing zeros. Therefore, the design choice of Gorilla to reserve six bits to denote the number of trailing zeros,7 actually increases the

  Source: https://github.com/duckdb/duckdb/pull/5044 (A2.23, A2.42)

  > This PR adds another compression method, which is very similar to Chimp, but can decompress in a fraction of the time that Chimp takes to decompress (from 5x slower to 2x slower than uncompressed).

  > By writing the significant bits in a byte-aligned way, reading is much faster because we will never have to deal with any bit-level offsets.

  Source: https://github.com/duckdb/duckdb-web/blob/abe8ff78d5d4f9f26c48188f4ad0c62dec08b569/_posts/2022-11-14-announcing-duckdb-060.md (A2.43)

  > While Patas generally has a slightly lower compression ratio than Chimp, it has significantly faster decompression speed, almost matching uncompressed data in read speed.

  Source: https://ir.cwi.nl/pub/33334/33334.pdf (in quote order: A2.24, A2.44, A2.40, A2.25, A2.26, A2.36, A2.37, A2.27)

  > tions introduce rounding errors, making Delta and FOR unusable for raw floating-point data.

  > We introduce ALP, a lightweight floating-point encoding that is vectorized [7]: it encodes and decodes arrays of 1024 values.

  > The first 13 datasets presented in Table 1 contain time series data.

  > 28 of the 30 datasets analyzed originate as decimals and are thus not "real" doubles; however, we think that this is representative of the majority of data people store in data systems as doubles.

  > is not very compressible in the first place (64-bit data takes at least 52 bits); but nevertheless, compression may still be worthwhile.

  > ALPrd is used when only low compression ratios can be achieved (maximum≈1.2x).

  > For instance, due to the high percentage of repeated values we could plug-in a DICTIONARY encoding before applying a floating-point encoding (or RLE, if the repeats are consecutive).

  > remarkable. ALP is x55 faster than Gorilla at decompression since the latter has complex if-then-else (i.e. branch mispredictions) and data dependencies that not only cause wait cycles, but also prevent SIMD.

  Source: https://github.com/duckdb/duckdb-web/blob/abe8ff78d5d4f9f26c48188f4ad0c62dec08b569/_posts/2024-02-13-announcing-duckdb-0100.md (A2.28)

  > The new compression scheme replaces Chimp and Patas. Inside DuckDB, ALP is **x2-4 times faster** than Patas (at decompression) achieving **compression ratios twice as high** (sometimes even much more).

- *Sort order and row group size (DuckDB docs).* Ordered data improves compression (authors' claim on LDBC SF300 `Comment.creationDate`, ~554M timestamps: 1.3 GiB ordered vs 3.3 GiB unordered), and larger row groups give more compression opportunities at the cost of per-thread write memory:

  Source: https://github.com/duckdb/duckdb-web/blob/abe8ff78d5d4f9f26c48188f4ad0c62dec08b569/docs/2.0/guides/performance/indexing.md (A2.29–A2.30)

  > The results show that simply keeping the column order allows for improved compression, yielding a 2.5× smaller storage size.

  > In a scenario where a table contains out-of-order `UUID`s, DuckDB has to scan many row groups to find a specific `UUID` value. An ordered `INTEGER` column allows skipping all row groups except those containing the value.

  Source: https://github.com/duckdb/duckdb-web/blob/abe8ff78d5d4f9f26c48188f4ad0c62dec08b569/docs/2.0/data/parquet/tips.md (A2.31)

  > Compression algorithms are only applied per row group, so the larger the row group size, the more opportunities to compress the data. On the other hand, larger row group sizes mean that each thread keeps more data in memory before flushing when streaming results.

- *Insertion order under small inserts (Alex Monahan, DuckDB blog, 2025 post).* About zone-map pruning rather than compression: rows inserted in small batches stay ordered largely by insertion time:

  Source: https://github.com/duckdb/duckdb-web/blob/abe8ff78d5d4f9f26c48188f4ad0c62dec08b569/_posts/2025-05-14-sorting-for-fast-selective-queries.md (A2.45)

  > If a workload is inserting data in small batches or a single row at a time, there is not an opportunity to effectively sort the data when it is being inserted. Instead, the data will be sorted largely by insertion time, which will only provide effective pruning for time-based filters.

- *Why DuckDB disables Parquet v2 encodings by default (Laurens Kuiper, DuckDB engineer, 2025 post).* Downstream reader compatibility overrides ratio; Kuiper reports (author's claim, TPC-H SF1 `lineitem` on M1 Max) that enabling Parquet v2 encodings still cuts file size ~30% under Snappy and ~11% under Zstd while speeding up writes ~15% and ~24%:

  Source: https://github.com/duckdb/duckdb-web/blob/abe8ff78d5d4f9f26c48188f4ad0c62dec08b569/_posts/2025-01-22-parquet-encodings.md (A2.32–A2.33)

  > Having a good compression ratio does not help users if their downstream application cannot read the file. Therefore, we had to disable writing these encodings by default.

  > When using [Snappy](https://github.com/google/snappy), DuckDB's default page compression algorithm for Parquet, which focuses mostly on speed, not compression ratio, the file is ~30% smaller and writing is ~15% faster with the encodings enabled. When using [zstd](https://github.com/facebook/zstd), which focuses more on compression ratio than speed, the file is ~11% smaller, and writing is ~24% faster with the encodings enabled.

**Inferred why.** Restricting `ZSTD` in DuckDB's native format to strings averaging over 4,096 characters (A2.4, A2.5) is consistent with Raasveldt's 2022 rationale that general-purpose codecs need large inputs to pay off and hurt small-block reads (A2.6–A2.8), though the 1.2.0 post itself states only "suitable for bigger strings" (*Inferred*).

**No stated rationale found.**
- *Time series:* Searching all 13 fetched `duckdb-web` posts and `docs/2.0` pages for `time[- ]?series` returned only 1 hit (`_posts/2025-09-24-sorting-again.md`, Laurens Kuiper noting in passing that Vergesort helps "time-series data, which is often stored in sorted order already", about sorting speed rather than compression). No fetched DuckDB document states a time-series compression design.
- *UUID compressibility:* `docs/2.0/guides/performance/indexing.md` discusses UUIDs only for zonemap row-group skipping (A2.30) and `_posts/2025-05-21-announcing-duckdb-130.md` introduces `uuidv7()` for uniqueness and sortability; neither states how UUID columns compress.
- *Uncompressed small appends before checkpoint and `DEFAULT_ROW_GROUP_SIZE = 122880`:* The fetched docs state that compression runs at checkpoint and that 122,880 is a multiple of the 2,048 vector size, without stating why small appends stay uncompressed until checkpoint or why 122,880 was picked over other multiples.

**Constraints.** In-process analytical RDBMS supporting in-place ACID updates and deletes (hence fixed-size 256 KiB blocks to avoid fragmentation); storage format backward compatible since v0.10, while forward compatibility is best-effort only (v2.0.0 files cannot be opened by DuckDB versions before 2.0, `docs/2.0/internals/storage.md`). Single-writer persistent file; compression runs in the same process at checkpoint, which synchronizes the WAL to the database file (`docs/2.0/sql/statements/checkpoint.md`; crash-recovery model beyond WAL-to-file synchronization is not stated in the fetched DuckDB docs). History: DuckDB 0.6.0 added Chimp/Patas, 0.10.0 replaced them with ALP, 1.2.0 added Zstd for long strings, and 1.3.0 added `DICT_FSST`.

**Costs and dissent.**
- Two-pass segment analysis adds checkpoint-time CPU (accepted by the authors in favour of file size, A2.10).
- Raasveldt's 2022 "only lightweight" rule was partially relaxed in DuckDB 1.2.0 by adding `ZSTD` for long strings (A2.5).
- Vendor measurements are corpus-specific: Raasveldt's 2022 block-size table (zstd 1.72× at 1 kB vs 2.73× at 1 MB) names no dataset; PR `#5044`'s 5×/2× decompression figures (A2.23), the 0.10.0 post's 2–4× speedup / twice-the-ratio claim (A2.28), and the 0.10.0 post's 184 MB vs 275 MB table name no dataset; the FSST paper's 2.44× `uuid` row uses 37-byte hyphenated text whose sample (`84e22ac0-2da5-11e8-...`) looks like time-based UUIDv1 rather than random UUIDv4; ALP's own authors note `ALPrd` reaches at most ~1.2× on high-precision doubles (A2.36) and suggest plugging in dictionary or RLE before ALP when values repeat (A2.37).
- *Dissenting comparable:* ClickHouse (B1.2, B1.3) chooses general-purpose `ZSTD` by default because its authors state codec CPU is usually outweighed by I/O reduction and other specialized codecs rarely add further improvement once `ZSTD` is present.

---

### A3. Apache ORC (`v2.3.1`)

Read 2026-12-04 (UTC). Sources: `apache/orc` tag `v2.3.1` (`ORCv1.md`, `ORCv2.md`, `core-java-config.md`, `RunLengthIntegerWriterV2.java`).

**What it does.**

- ORC partitions a file into independent stripes (spec says ~200 MB; Java writer default `orc.stripe.size` is 64 MiB) and row-group index strides (default 10,000 rows). Each column is split into typed streams (`PRESENT`, `DATA`, `LENGTH`, `SECONDARY`).
- Nulls use a Boolean RLE `PRESENT` stream that is omitted entirely from a stripe when all values are non-null.
- Integer columns use RLE v2, which selects per run (up to `MAX_SCOPE = 512` values in `RunLengthIntegerWriterV2.java`) among four sub-encodings: `Short Repeat`, `Direct`, `Patched Base` (95th-percentile bit width with a 5% patch list for outliers), and `Delta` (for monotonic sequences).
- String columns use either dictionary (sorted lexicographically) or direct encoding; the Java writer chooses automatically after the first 10,000 rows using `orc.dictionary.key.threshold` (default 0.8 distinct-to-non-null ratio).
- Timestamps split into a `DATA` stream (seconds since 2015-01-01, signed integer RLE) and a `SECONDARY` stream (nanoseconds with trailing decimal zeros stripped). Floats and doubles are written raw IEEE 754 (`DIRECT`) in v1.
- An optional general-purpose codec (`ZLIB`, `SNAPPY`, `LZO`, `LZ4`, `ZSTD`, `BROTLI`) compresses each stream in independent chunks (default 256 KiB); if a compressed chunk is larger than the original, the original bytes are stored uncompressed. The Java writer exposes separate `orc.encoding.strategy` and `orc.compression.strategy` knobs (both default `SPEED`) to trade speed against integer-encoding or codec compression level (`core-java-config.md`).

Source: https://github.com/apache/orc/blob/v2.3.1/site/specification/ORCv1.md (A3.1–A3.8, A3.10)

> Hive's RCFile was the standard format for storing tabular data in Hadoop for several years. However, RCFile has limitations because it treats each column as a binary blob without semantics.

> ORC uses type specific readers and writers that provide light weight compression techniques such as dictionary encoding, bit packing, delta encoding, and run length encoding -- resulting in dramatically smaller files. Additionally, ORC can apply generic compression using zlib, or Snappy on top of the lightweight compression for even smaller files.

> * Delta - used for monotonically increasing or decreasing sequences

> The patched base encoding is used for integer sequences whose bit widths varies a lot. The minimum signed value of the sequence is found and subtracted from the other values. The bit width of those adjusted values is analyzed and the 95 percentile of the bit width is chosen as W. The 5% of values larger than W use patches from a patch list to set the additional bits.

> If all of a column's values in a stripe are non-null, the PRESENT stream is omitted from the stripe.

> A direct encoding should be preferred when there are many distinct values. In all of the encodings, the PRESENT stream encodes whether the value is null. The Java ORC writer automatically picks the encoding after the first row group (10,000 rows).

> Because the number of nanoseconds often has a large number of trailing zeros, the number has trailing decimal zero digits removed and the last three bits are used to record how many zeros were removed.

> one of the requirements for ORC is that the reader be able to skip over compressed bytes without decompressing the entire stream. To manage this, ORC writes compressed streams in chunks with headers as in the figure below.

> Larger chunks lead to better compression, but require more memory. The chunk size is recorded in the Postscript so that readers can allocate appropriately sized buffers.

Source: https://github.com/apache/orc/blob/v2.3.1/site/_docs/core-java-config.md (A3.11)

> Define the encoding strategy to use while writing data. Changing this will only affect the light weight encoding for integers. This flag will not change the compression level of higher level compression codec (like ZLIB).

**Stated why.**

- *Typed encodings plus layered codec (ORC project).* Hive's predecessor RCFile treated columns as untyped binary blobs without semantics (A3.10); retaining table types lets ORC apply type-specific lightweight encodings and then layer a generic codec for smaller files (A3.1).
- *Patched Base (ORC project).* Used for integer sequences whose bit widths vary widely (A3.3).
- *Independent compression chunks (ORC project).* Chunking lets readers skip compressed bytes without decompressing a full stream, trading memory for compression ratio via chunk size (A3.7, A3.8).
- *Timestamp nanosecond trimming (ORC project).* Trailing decimal zeros are common in nanosecond timestamps and are stripped into a 3-bit exponent before integer RLE (A3.6).

**Inferred why.** Using the 95th-percentile bit width with a 5% patch list in Patched Base (A3.3) prevents infrequent outliers from widening every value's bit width, though `ORCv1.md` never uses the word "outlier" (*Inferred*). Splitting timestamps into a seconds stream and a nanoseconds stream allows monotonic or slowly advancing seconds to hit RLE v2 `Delta` without nanosecond jitter widening every delta; the specification states the layout and the trailing-zero reason for nanoseconds, not that seconds-delta interaction (*Inferred*).

**No stated rationale found.**
- *Time series and UUIDs:* Searching all three fetched ORC spec/config files (`ORCv1.md`, `ORCv2.md`, `core-java-config.md`) returned 0 hits for `time[- ]?series` and 0 hits for `uuid`.
- *Default codec and stripe-size gap:* `ORCv1.md` states no guidance on choosing among `ZLIB`/`SNAPPY`/`LZ4`/`ZSTD` and does not explain why the spec cites ~200 MB stripes while `core-java-config.md` defaults `orc.stripe.size` to 64 MiB.

**Constraints.** Originated in Apache Hive 0.11 to replace RCFile for batch Hadoop/object-store analytics with large independent stripes and parallel task splits. History: v1 wrote floats/doubles raw and sorted dictionaries at write time, both listed as planned changes in `ORCv2.md` (A3.9). Guarantees/failure model beyond postscript-bounded chunk expansion: not stated in the fetched ORC files.

**Costs and dissent.**
- Larger compression chunks increase both writer and reader buffer memory (A3.8).
- The project's own evolving `ORCv2.md` draft lists two known limitations of v1: raw IEEE 754 float/double storage (`Create a better float/double encoding that splits mantissa and exponent`) and lexicographically sorting every string dictionary at write time:

  Source: https://github.com/apache/orc/blob/v2.3.1/site/specification/ORCv2.md (A3.9)

  > * Stop sorting dictionaries and record the sort order separately in the index.

- *Dissenting comparable:* Lance (E2.1) abolishes large multi-column stripes/row groups altogether because its authors state they force either runt pages on cloud storage or excessive writer RAM buffering.

---

## Group B: Engines that state rules about sort order and cardinality

### B1. ClickHouse MergeTree (`v26.9.45.22-stable`, `clickhouse-docs` `89036285e3`, `codec.mdx` `97c030682c`, McDiarmid 2022)

Read 2026-12-04 (UTC). Sources: `ClickHouse/ClickHouse` tag `v26.9.45.22-stable`, `ClickHouse/clickhouse-docs` commit `89036285e33b88b424ebc397cce3cb70e9c2b5a9`, unreleased `master` commit `97c030682c8faec567d04817d447305bedcf2a8d` for `codec.mdx` (explicitly labelled below), and ClickHouse engineer Dale McDiarmid's 2022-12-14 blog post.

**What it does.**

- MergeTree tables physically sort rows on disk by the table's sorting/primary key, group rows into 8,192-row granules, and store each column compressed in per-part files (`Wide` format: one file per column; `Compact` format: all columns in one file for small parts).
- In `v26.9.45.22-stable`, the default codec is `LZ4` self-managed and `ZSTD` in ClickHouse Cloud (`codec.mdx`). In unreleased `master` (`97c030682c`), the default shifts to `ZSTD(3)` with parts smaller than 100 MiB compressed using `LZ4` on insert and recompressed to `ZSTD(3)` on merge.
- Specialized preprocessing codecs (`Delta`, `DoubleDelta`, `Gorilla`, `T64`, `GCD`, `FPC`, beta `ALP`) can be chained before a general codec per column in `CREATE TABLE`. An experimental setting (`enable_adaptive_codec_selection`) evaluates codecs per block during background merges/mutations and writes incompressible blocks (e.g. hashes) raw.
- `LowCardinality` dictionary-encodes columns (documented thresholds: `< 10,000` distinct values usually helps; `> 100,000` can perform worse). `Nullable` adds a separate `UInt8` null-mask file per column. The `JSON` type flattens paths into typed subcolumns per data part (up to a configurable path limit; codecs cannot be specified per subcolumn). `UUID` values are stored as 16 random bytes and historically sorted by their second half (`uuid.mdx`).
- On the ingest path, clients may compress wire payloads (`LZ4` default on native protocol, `ZSTD` optional) and are encouraged to batch inserts in bulk (e.g. 20,000 rows at once) or use asynchronous inserts, and may pre-sort batches; the server decompresses the wire payload, sorts if needed, compresses columns into a new part, and later decompresses, merges and recompresses parts in background merges (and table-level `TTL` clauses may recompress aged parts via `RECOMPRESS`). Asynchronous inserts move batching to an in-memory server buffer.

Source: https://github.com/ClickHouse/clickhouse-docs/blob/89036285e33b88b424ebc397cce3cb70e9c2b5a9/docs/data-compression/compression-in-clickhouse.md (B1.1–B1.4)

> When these values are sorted, identical values are located adjacently to each other and compression algorithms exploit contiguous patterns in data.

> The overhead of any compression algorithm with respect to CPU is in most cases outweighed by the reduction in IO.

> `ZSTD` is an effective codec on delta data - conversely, delta encoding can improve `ZSTD` compression. In the presence of `ZSTD`, other codecs rarely offer further improvement.

> We rarely see sufficient benefits on values higher than 3 for the increased cost of compression (slower insertion).

Source: https://github.com/ClickHouse/clickhouse-docs/blob/89036285e33b88b424ebc397cce3cb70e9c2b5a9/docs/guides/best-practices/sparse-primary-indexes.md (B1.5–B1.8)

> In general, a compression algorithm benefits from the run length of data (the more data it sees the better for compression)

> Therefore the `cl` values are most likely in random order and therefore have a bad locality and compression ration, respectively.

> A compromise between fastest retrieval and optimal data compression is to use a compound primary key where the UUID is the last key column, after low(er) cardinality key columns that are used to ensure a good compression ratio for some of the table's columns.

> However if the key columns in a compound primary key have big differences in cardinality, then it is [beneficial for queries](/guides/best-practices/sparse-primary-indexes#generic-exclusion-search-algorithm) to order the primary key columns by cardinality in ascending order.

Source: https://github.com/ClickHouse/ClickHouse/blob/v26.9.45.22-stable/docs/reference/statements/create/table/codec.mdx (B1.9–B1.13)

> Some of these codecs do not compress data themselves, they instead preprocess the data such that a second compression stage using a general-purpose codec can achieve a higher data compression rate.

> Optimal compression rates are achieved for monotonic sequences with a constant stride, such as time series data.

> The specialized codecs above can shrink the right data dramatically, but choosing them takes expertise, and no single choice fits a column whose data changes over time.

> The work happens in the background, on merges and mutations, where the data is recompressed anyway. Insert speed is unaffected.

> Here `time` grows steadily, so `T64`, which stores only the bits that vary within a block, beat the default codec on every block. `user_id` holds hashes that no codec can shrink, so its blocks were stored raw:

Source: https://github.com/ClickHouse/ClickHouse/blob/97c030682c8faec567d04817d447305bedcf2a8d/docs/reference/statements/create/table/codec.mdx (B1.14, unreleased `master` as of 2026-12-03)

> By default, ClickHouse compresses data with `ZSTD(3)`. Parts of `MergeTree` tables that are smaller than 100 MiB when written are compressed with the faster `LZ4`, and merges recompress them with `ZSTD(3)` once they grow larger

Source: https://github.com/ClickHouse/ClickHouse/blob/v26.9.45.22-stable/docs/reference/data-types/lowcardinality.mdx (B1.15)

> If a dictionary contains less than 10,000 distinct values, then ClickHouse mostly shows higher efficiency of data reading and storing. If a dictionary contains more than 100,000 distinct values, then ClickHouse can perform worse in comparison with using ordinary data types.

Source: https://github.com/ClickHouse/ClickHouse/blob/v26.9.45.22-stable/docs/reference/data-types/nullable.mdx (B1.16)

> Because of an additional file, `Nullable` column consumes additional storage space compared to a similar normal one.

Source: https://github.com/ClickHouse/ClickHouse/blob/v26.9.45.22-stable/docs/reference/data-types/uuid.mdx (B1.17)

> UUIDs are internally treated as a sequence of 16 random bytes with [8-4-4-4-12 representation](https://en.wikipedia.org/wiki/Universally_unique_identifier#Textual_representation) at SQL level.

Source: https://github.com/ClickHouse/ClickHouse/blob/v26.9.45.22-stable/docs/concepts/best-practices/json-type.mdx (B1.18)

> The JSON type enables efficient columnar storage by flattening paths into subcolumns.

**Stated why.**

- *Ascending cardinality in sorting keys (ClickHouse project docs).* Putting a low-cardinality column first keeps runs long and leaves secondary columns locally ordered; putting a high-cardinality column (such as a UUID) first scatters lower-cardinality columns into near-random order, degrading their compression (B1.5–B1.7). On the docs' 8.87M-row web analytics sample (authors' claim), `UserID` took 11.24 MiB under `(URL, UserID, IsRobot)` vs 877.47 KiB under `(IsRobot, UserID, URL)`.
- *Specialized codecs vs plain `ZSTD` (ClickHouse docs; Dale McDiarmid, ClickHouse engineer).* Preprocessing codecs help monotonic/constant-stride sequences (`Delta`, `DoubleDelta`, `T64`) and slowly changing floats (`Gorilla`, `ALP`), and `Delta` improves `ZSTD`; however, in the presence of `ZSTD`, other specialized codecs rarely improve further and can worsen storage on unsuitable floats (B1.3, B1.9, B1.10, B1.22 below).
- *Background adaptive selection and merge-time recompression (ClickHouse docs).* Manual codec tuning demands expertise and breaks when distributions shift, so adaptive selection runs during background merges/mutations without slowing inserts (B1.11, B1.12).
- *Batching, small parts, wire codec and async inserts (ClickHouse docs).* Small parts compress less effectively and increase merge load, so clients are encouraged to batch (e.g. 20,000 rows) or use async inserts (B1.19, B1.24); client wire compression defaults to `LZ4` unless bandwidth or egress costs warrant `ZSTD` (B1.20); async inserts move batching to a server buffer to cut part-creation overhead and CPU (B1.21), and data cannot be queried until it is flushed (B1.23):

  Source: https://github.com/ClickHouse/clickhouse-docs/blob/89036285e33b88b424ebc397cce3cb70e9c2b5a9/docs/tips-and-tricks/too-many-parts.md (B1.19)

  > reduced compression efficiency as smaller data blocks compress less effectively, higher I/O overhead from more file handles and seek operations, and slower background merges giving the merge scheduler more work.

  Source: https://github.com/ClickHouse/clickhouse-docs/blob/89036285e33b88b424ebc397cce3cb70e9c2b5a9/docs/best-practices/selecting_an_insert_strategy.md (B1.20)

  > Best practice: Use LZ4 unless you have constrained bandwidth or incur data egress costs — then consider ZSTD.

  Source: https://github.com/ClickHouse/clickhouse-docs/blob/89036285e33b88b424ebc397cce3cb70e9c2b5a9/docs/best-practices/_snippets/_async_inserts.md (B1.21, B1.23)

  > Asynchronous inserts shift batching responsibility from the client to the server by writing incoming data to an in-memory buffer, then flushing it to storage based on configurable thresholds. This approach significantly reduces part creation overhead, lowers CPU usage, and ensures ingestion remains efficient—even under high concurrency.

  > However, until a flush occurs, the data can't be queried.

  Source: https://github.com/ClickHouse/clickhouse-docs/blob/89036285e33b88b424ebc397cce3cb70e9c2b5a9/docs/managing-data/core-concepts/parts.md (B1.24)

  > To minimize the number of initial parts and the overhead of merges, database clients are [encouraged](https://clickhouse.com/blog/asynchronous-data-inserts-in-clickhouse#data-needs-to-be-batched-for-optimal-performance) to either insert tuples in bulk, e.g. 20,000 rows at once, or to use the [asynchronous insert mode](https://clickhouse.com/blog/asynchronous-data-inserts-in-clickhouse)

  Source: https://github.com/ClickHouse/ClickHouse/blob/v26.9.45.22-stable/docs/reference/engines/table-engines/mergetree-family/mergetree.mdx (B1.25)

  > Table-level `TTL` can also specify the logic of automatic moving data between disks and volumes, or recompressing parts where all the data has been expired.

**Inferred why.** In unreleased `master` (`97c030682c`, B1.14), writing parts under 100 MiB with `LZ4` and recompressing to `ZSTD(3)` on merge keeps hot ingest CPU low while shifting heavier compression to background compaction, though `codec.mdx` does not state why the threshold is 100 MiB (*Inferred*).

**No stated rationale found.**
- *UUID compressibility:* `uuid.mdx` documents 16-byte layout and second-half sorting (relevant to primary-key pruning) without stating how a `UUID` column compresses.
- *Thresholds:* No mechanism is stated for the 10,000/100,000 `LowCardinality` cutoffs in `lowcardinality.mdx` (and McDiarmid's 2022 post says effective "to a cardinality of a few hundred thousand"), for the 8,192 granule size in `mergetree.mdx`, for why `JSON` subcolumns disallow codecs (`json-type.mdx`), or for the 100 MiB `LZ4` threshold in `codec.mdx`.

**Constraints.** Dedicated analytical DBMS server with LSM-style immutable parts, background merge threads, sparse primary indexes and optional object-storage/cloud deployment where I/O and cache density dominate. Guarantees and failure model: synchronous inserts and default `wait_for_async_insert = 1` acknowledge only after data is flushed to disk (returning flush errors to the client), whereas `wait_for_async_insert = 0` ("fire-and-forget") acknowledges on buffering with no persistence guarantee and no dead-letter queue (`_async_inserts.md`). History: self-managed ClickHouse defaulted to `LZ4` while ClickHouse Cloud defaulted to `ZSTD(1)`, and unreleased `master` (`97c030682c`, B1.14) transitions the default to `ZSTD(3)` with `LZ4` for parts under 100 MiB.

**Costs and dissent.**
- Every background merge decompresses input parts, merges sorted streams and recompresses the output (`merges.mdx`: "from the parts to be merged are decompressed and loaded into memory").
- `Nullable` adds a separate file and almost always hurts performance (`nullable.mdx`: "Using `Nullable` almost always negatively affects performance").
- Wrong specialized codecs can expand data; McDiarmid's 2022 post (author's claim, weather dataset) found `FPC` and `Gorilla` increased storage on a `Float32` coordinate column, and plain `ZSTD` outperformed specialized codecs:

  Source: https://clickhouse.com/blog/optimize-clickhouse-codecs-compression-schema (B1.22)

  > Maybe surprisingly, FPC and Gorilla increase our storage requirements. If we remove these columns, we see the plain ZSTD outperforms any codec.

- `codec.mdx` (`97c030682c`) reports (authors' claim, ClickBench `hits` on AWS instances, ClickHouse 26.12) that `ZSTD(1)` shrinks data 33%–47% relative to `LZ4` while compressing 1.5–1.7× slower and decompressing ~2× slower.
- *Dissenting comparables:* Apache Iceberg (D5.1) explicitly allows streaming writers to skip sorting at write time when sorting is prohibitively expensive, and BtrBlocks (E3.1) rejects general-purpose codecs on top of lightweight encodings because its authors found them inefficient to decompress.

---

### B2. TimescaleDB columnar compression / hypercore (`2.32.2`, `timescale/docs` `a28536b219`, Freedman 2023)

Read 2026-12-04 (UTC). Sources: `timescale/timescaledb` tag `2.32.2`, `timescale/docs` commit `a28536b21937249fbe2b9bbf642a51039369153a`, and Mike Freedman's 2023-11-14 engineering post.

**What it does.**

- TimescaleDB ingests recent time-series rows into uncompressed row-oriented PostgreSQL chunks and later converts older chunks into compressed columnar batches of up to `TARGET_COMPRESSED_BATCH_SIZE = 1000` rows (`src/guc.h`), grouped by `segmentby` columns and sorted by `orderby` columns (defaulting `orderby` to the time column).
- Per-type algorithms are chosen automatically (`compression-methods.md`, `tsl/src/compression/README.md`): integers, timestamps and booleans use delta-of-delta, Simple-8b and RLE (with a newer Adaptive Integer Compressor, `aic`, separating NULLs from valid values and picking an encoding per block); floats use Gorilla-style XOR (plus optional dictionary); other types use dictionary encoding with automatic fallback when cardinality is high.
- For `JSONB`, TimescaleDB tries dictionary compression and falls back to PostgreSQL TOAST (`pglz` or `lz4`) when values are unique or nearly unique.
- `tsl/src/compression/README.md` (`2.32.2`) documents a dedicated `UUID Compressor` targeting UUIDv7: it delta-of-delta encodes the timestamp half, stores the second 64-bit half uncompressed, and optionally recompresses the whole batch with a dictionary if cardinality is low.

Source: https://github.com/timescale/docs/blob/a28536b21937249fbe2b9bbf642a51039369153a/use-timescale/compression/about-compression.md (B2.1–B2.3)

> Ordering the data will have a great impact on the compression ratio and performance of your queries. Rows that change over a dimension should be close to each other.

> Number of rows that are compressed together in a single batch (like the ones we see above) is 1000.

> If your chunk does not contain enough data to create big enough batches, your compression ratio will be reduced.

Source: https://github.com/timescale/docs/blob/a28536b21937249fbe2b9bbf642a51039369153a/_troubleshooting/compression-high-cardinality.md (B2.4)

> Low compression rates are often caused by [high cardinality][cardinality-blog] of the segment key. This means that the column you selected for grouping the rows during compression has too many unique values. This makes it impossible to group a lot of rows in a batch. To achieve better compression results, choose a segment key with lower cardinality.

Source: https://github.com/timescale/docs/blob/a28536b21937249fbe2b9bbf642a51039369153a/use-timescale/hypercore/compression-methods.md (in quote order: B2.13, B2.5, B2.6, B2.7)

> With time-series datasets where data collection happens at regular intervals, you can apply delta-of-delta encoding to the time column, which results in only needing to store a series of zeroes.

> Techniques like delta-encoding don't work well for floats, because they do not reduce the number of bits sufficiently.

> Dictionary compression doesn't always result in savings. If your dataset doesn't have a lot of repeated values, then the dictionary is the same size as the original data. TimescaleDB automatically detects this case, and falls back to not using a dictionary in that scenario.

> It does not perform when each JSONB value is unique or nearly unique.

Source: https://github.com/timescale/timescaledb/blob/2.32.2/tsl/src/compression/README.md (B2.8–B2.9)

> The uuid compressor is a compression algorithm that aims at storing UUID v7 values compressed as much as possible by taking advantage of the timestamp values being present in the UUID.
>
> The first part of the UUID where the timestamp resides is stored using the delta-delta algorithm. The second part of the UUID is stored without compression, as a sequence of uint64 values.
>
> The algorithm checks the cardinality of the values in the compressed batch and based on the cardinality it decides wether it is worth to recompress the batch using the dictionary compression algorithm.

> The column has many rows for the same column value so that the segments will have many rows.

Source: https://github.com/timescale/timescaledb/blob/2.32.2/tsl/src/compression/algorithms/aic/README.md (B2.10)

> - better tolerate small batch sizes than DD

**Stated why.**

- *Why columnar over row-store TOAST (Mike Freedman, Timescale post).* Row-oriented storage scatters like values across columns:

  Source: https://www.tigerdata.com/blog/building-columnar-compression-in-a-row-oriented-database (B2.11–B2.12)

  > TOAST’s compression handles data row-by-row, but this row-oriented architecture scatters the homogeneity that compression algorithms thrive on, leading to a fundamental ceiling on how operational a compression can be.

  > you could keep the most recent data (e.g., the last week) in the traditional uncompressed, row-oriented PostgreSQL structure. This supports high ingest rates and is also great for point queries about recent data:

- *Why segment cardinality and batch fullness govern ratio (Timescale docs and source README).* Each compressed batch targets 1,000 rows per segment; a high-cardinality `segmentby` key splits a chunk into many tiny segments, starving batches of rows and lowering ratio (B2.3, B2.4, B2.9).
- *Why a dedicated UUIDv7 compressor (TimescaleDB engineers, `README.md`).* It "aims at storing UUID v7 values compressed as much as possible by taking advantage of the timestamp values being present in the UUID" (B2.8); as noted under "What it does", the implementation stores the second 64-bit half uncompressed unless batch cardinality triggers dictionary recompression.
- *Why recent chunks stay uncompressed (Freedman 2023).* Keeps ingest throughput and recent point queries fast, deferring columnar compression to older chunks (B2.12).

**Inferred why.** Keeping batches at 1,000 rows rather than Parquet-scale multi-megabyte row groups aligns with storing each compressed mini-batch as a single PostgreSQL tuple row inside a chunk table, allowing updates/point queries to touch small units (*Inferred* from Freedman 2023 and `guc.h`).

**No stated rationale found.** Neither `about-compression.md` nor `src/guc.h` states why `TARGET_COMPRESSED_BATCH_SIZE` is specifically `1000` rather than another number, and `tsl/src/compression/README.md` states no rationale for leaving the second 64-bit half of UUIDv7 uncompressed.

**Constraints.** Built as a PostgreSQL extension on top of PostgreSQL heap tables and TOAST, supporting SQL queries, backward time scans and DML on compressed chunks. History: added columnar chunk compression on top of PostgreSQL because row-oriented TOAST scattered column homogeneity (B2.11), and later introduced the Adaptive Integer Compressor (`aic`) to better tolerate small batches (B2.10). Guarantees/failure model beyond PostgreSQL rowstore/chunk semantics: not stated in the fetched TimescaleDB files.

**Costs and dissent.**
- Converting a large backlog of uncompressed chunks risks out-of-memory errors (`columnstore-backlog-ooms.md` advises bounding `maxchunks_to_compress`); merging chunks requires decompressing first; DML on compressed tuples may require converting mini-batches back to rowstore.
- Freedman's 2023 post states compression reduces large PostgreSQL tables "up to 10-20x" without naming a dataset in that passage (vendor claim only).
- *Dissenting comparable:* Grafana Loki (D3.7) compresses cut blocks in memory shortly after ingest rather than leaving recent chunks uncompressed because its authors state holding uncompressed order-agnostic blocks in RAM is unacceptable for memory TCO.

---

### B3. C-Store and Vertica (Stonebraker et al. VLDB 2005; Abadi et al. SIGMOD 2006; Lamb et al. VLDB 2012)

Read 2026-12-04 (UTC). Sources: Stonebraker et al. (VLDB 2005), Abadi, Madden & Ferreira (SIGMOD 2006), Lamb et al. (VLDB 2012).

**What it does.**

- C-Store splits storage into an uncompressed, writable **Write Store (WS)** for recent inserts and a compressed, sorted **Read Store (RS)** fed by a background Tuple Mover. In the RS, every column uses one of four encodings determined by two axes: whether the column is sorted by itself (`self-order`) or by another column (`foreign-order`), and whether it has few or many distinct values (Type 1: self-order, few distinct → RLE triples; Type 2: foreign-order, few distinct → RLE bitmaps; Type 3: self-order, many distinct → deltas; Type 4: foreign-order, many distinct → unencoded).
- Vertica (C-Store's commercial successor) ships an `Auto` encoding chooser alongside RLE (low-cardinality sorted), Delta Value (many-valued unsorted integers), Block Dictionary (few-valued unsorted), Compressed Delta Range (floats), and Compressed Common Delta (sorted periodic timestamps/keys). Its Tuple Mover merges small Read-Optimized Store (ROS) containers into larger ones.

Source: https://www.cs.umd.edu/~abadi/papers/vldb.pdf (B3.1–B3.3)

> Columns in the RS are compressed using one of 4 encodings. The encoding chosen for a column depends on its ordering (i.e., is the column ordered by values in that column (self-order) or by corresponding values of some

> Type 4: Foreign-order, many distinct values: If there are a large number of values, then it probably makes sense to leave the values unencoded. However, we are still investigating possible compression techniques for this

> Since we assume that WS is trivial in size relative to RS, we make no effort to compress data values; instead we represent all data directly.

Source: https://www.cs.umd.edu/~abadi/papers/abadisigmod06.pdf (B3.4–B3.5)

> beneficial to have low cardinality columns serve as the leftmost sort orders in the projection (to increase the average run-lengths of columns to the right). The more order and locality in a column, the better.

> found that their decompression costs were prohibitively expensive for use inside of a database system.

Source: https://www.vldb.org/pvldb/vol5/p1790_andrewlamb_vldb2012.pdf (in quote order: B3.6, B3.7, B3.8, B3.10, B3.9)

> Numerous small ROS containers decrease compression

> Sorting the data before applying gzip makes it much more compressible resulting in a compressed size of 2.2 MB. However, by avoiding strings and using a suitable encoding, Vertica stores the same data in 0.6 MB.

> By sorting the data on metric, meter, and collection time, Vertica not only optimizes common query predicates (which specify the metric or a time range), but exposes great compression opportunities for each column.

> Collection Time Stamp: The regular collection intervals present a great compression opportunity. Vertica compressed this column to 20 MB.

> Some are much more random, and less compressible. However, Vertica compressed the data to only 363MB.

**Stated why.**

- *Sort-key column ordering (Abadi et al., SIGMOD 2006).* Placing low-cardinality columns leftmost in the sort key lengthens runs in columns to the right (B3.4).
- *Leaving the write store uncompressed (Stonebraker et al., VLDB 2005).* The authors assume WS is "trivial in size relative to RS" and therefore make no effort to compress it (B3.3); the Tuple Mover transfers its data into the compressed RS.
- *Rejecting some heavyweight codecs inside the query engine (Abadi et al., SIGMOD 2006).* The authors used a Lempel-Ziv implementation "optimized for decompression performance" for their experiments, but found other heavyweight schemes, "including Huffman and Arithmetic encoding", prohibitively expensive to decompress inside the database (B3.5); operating directly on lightweight encodings saved CPU as well as I/O (`abadisigmod06.pdf`: "cost models that only take into account I/O costs will likely perform poorly").
- *Column-by-column time-series breakdown (Lamb et al., VLDB 2012).* On a customer meter-data dataset (authors' claim, 200M rows of metric, meter, timestamp, 64-bit float: 6,200 MB CSV → 1,050 MB gzip → 418 MB Vertica), sorting on `(metric, meter, time)` compressed `metric` to 5 KB via RLE and regular `timestamp` to 20 MB (B3.10), leaving the noisier 64-bit float values responsible for 363 MB of the 418 MB total (B3.8, B3.9). On 1M random integers in `[1, 10M]` (authors' claim), sorting cut gzip from 3.6 MB to 2.2 MB in prose (2.3 MB in the paper's table—an internal inconsistency in the paper) while Vertica's encoding reached 0.6 MB (B3.7).

**Inferred why.** None needed beyond the authors' explicit statements above.

**No stated rationale found.** C-Store (Stonebraker et al., VLDB 2005) leaves Type 4 (foreign-order, many distinct values) unencoded with "we are still investigating possible compression techniques" (B3.2). Lamb et al. (VLDB 2012) §6.3 states that Vertica's Database Designer chooses projection sort order to optimize query-workload performance and then picks encodings empirically for those sort orders, but it leaves how the Designer "resolve[s] conflicts when different queries are optimized by different projections" "beyond the scope of this paper".

**Constraints.** Multi-projection analytical column store built for read-heavy warehousing with background Tuple Mover merges and dedicated storage servers. History: Vertica commercialized the C-Store research architecture seven years later, revising C-Store's four-encoding menu into `Auto` plus type-specific encodings (Lamb et al., VLDB 2012 §3.4). Guarantees and failure model: C-Store achieves high availability through K-safety (overlapping projections across sites, Stonebraker et al. §1–2) and recovers crashed sites by replaying updates from surviving K-safe peers rather than traditional DBMS redo-log recovery (Stonebraker et al. §5).

**Costs and dissent.**
- Numerous small ROS containers degrade compression (B3.6).
- In Abadi et al. (SIGMOD 2006), bit-vector encoding had the slowest decompression cost and degraded CPU-bound queries; the authors conclude that encoding choice depends on query workload as well as data distribution.
- *Dissenting comparable:* BigQuery Capacitor (B4.1–B4.4) shows that, on a small illustration, the optimal non-lexicographic row permutation produces better results than lexicographic sort by any combination of columns "for the given input", and uses a bounded-runtime approximation weighted by column width and query usage because the optimum is NP-complete.

---

### B4. BigQuery Capacitor (Pasumansky 2016; BigQuery clustered tables docs)

Read 2026-12-04 (UTC). Sources: Mosha Pasumansky (Dremel / BigQuery Technical Lead), 2016-04-26 Google Cloud blog post; BigQuery clustered-tables documentation (fetched 2026-12-04).

**What it does.**

- At load time, Capacitor analyzes column statistics and reorders input rows to maximize run-length compression across columns, using a bounded-runtime approximation model weighted by column width (e.g., long strings) and query-filter frequency rather than pure lexicographic sorting.
- BigQuery separately exposes user-defined table clustering, which sorts storage blocks on specified columns for query pruning.

Source: https://cloud.google.com/blog/products/bigquery/inside-capacitor-bigquerys-next-generation-columnar-storage-format (B4.1–B4.4)

> This permutation is the optimal solution for the given input, and it produces better results than lexicographical sort by any combination of columns.

> Unfortunately, finding the optimal solution is known to be a NP-complete problem in computer science, which means that finding the optimal solution is not practical, even for a modest number of input rows, let alone for millions and billions of rows of typical input to BigQuery.

> Some might be very long strings, where shorter RLE runs are more beneficial than longer runs on the small integers column.

> Capacitor builds an approximation model that takes into account all relevant factors and comes up with a reasonable solution. The runtime of evaluating this model is bound, since we wouldn’t want data import to BigQuery to take forever!

**Stated why.**

- *Why non-lexicographic row reordering (Mosha Pasumansky, BigQuery Tech Lead).* On his 7-row, 3-column illustration, optimal row reordering yields 9 runs vs 21 unsorted and beats any lexicographic column order (B4.1), and because "not all columns are born equal", even shorter runs on a very long string column can be worth more than longer runs on a small-integer column, so the model weights columns by width (B4.3).
- *Why an approximation with bounded runtime (Pasumansky).* Exact optimal reordering is NP-complete and too slow at ingestion scale (B4.2, B4.4).

**Inferred why.** None needed beyond Pasumansky's stated reasoning.

**No stated rationale found.**
- Searching the fetched BigQuery clustered-tables documentation (`cloud.google.com/bigquery/docs/clustered-tables`) for `compress` returned 0 hits (12 hits for `time[- ]?series` relate to partitioning/pruning, not compression).
- Pasumansky's 2016 post gives no measured compression ratios and makes no time-series-specific statement.

**Constraints.** Managed cloud data warehouse controlling both bulk load and distributed query execution on immutable shards. History: Capacitor succeeded BigQuery's earlier ColumnIO storage format (Pasumansky 2016 post). Guarantees/failure model: not stated in the fetched BigQuery blog post and clustered-tables docs.

**Costs and dissent.** Row reordering adds load-time CPU (hence the bounded approximation model, B4.4) and destroys input arrival order unless preserved separately. *Dissenting comparable:* Apache Iceberg (D5.1) explicitly allows streaming writers to skip sorting on write when sorting is prohibitively expensive, deferring reordering to offline maintenance.

---

## Group C: General-purpose codecs

### C1. Zstandard (`v1.6.0`, RFC 8878)

Read 2026-12-04 (UTC). Sources: `facebook/zstd` tag `v1.6.0` (`README.md`, `lib/zstd.h`) and IETF RFC 8878 (Collet & Kucherawy, Feb 2021).

**What it does.**

- Zstandard provides configurable compression levels (`ZSTD_CLEVEL_DEFAULT == 3`, up to `--ultra` levels `>= 20`), an adjustable sliding window (`ZSTD_c_windowLog`), and optional trained dictionaries for families of small correlated inputs.

Source: https://github.com/facebook/zstd/blob/v1.6.0/README.md (C1.1–C1.4)

> targeting real-time compression scenarios at zlib-level and better compression ratios.

> Decompression speed is preserved and remains roughly the same at all settings,

> The smaller the amount of data to compress, the more difficult it is to compress. This problem is common to all compression algorithms, and reason is, compression algorithms learn from past data how to compress future data. But at the beginning of a new data set, there is no "past" to build upon.

> Dictionary gains are mostly effective in the first few KB. Then, the compression algorithm will gradually use previously decoded content to better compress the rest of the file.

Source: https://github.com/facebook/zstd/blob/v1.6.0/lib/zstd.h (C1.5)

>     unsigned windowLog;       /**< largest match distance : larger == more compression, more memory needed during decompression */

Source: https://www.rfc-editor.org/rfc/rfc8878.txt (C1.6–C1.7)

> In general, larger Window_Size values tend to improve the compression ratio, but at the cost of increased memory usage.

> support values of Window_Size up to 8 MB and for encoders not to generate frames requiring a Window_Size larger than 8 MB.  It's merely a recommendation though, and decoders are free to support higher or lower limits, depending on local limitations.

**Stated why.**

- *Speed/ratio asymmetry (Zstandard maintainers).* Designed to reach or beat `zlib` ratios at real-time speeds while keeping decompression speed roughly constant across compression levels (C1.1, C1.2).
- *Small-input degradation (Zstandard maintainers).* Every general-purpose compressor learns patterns from prior bytes in the stream, so small inputs have little history; trained dictionaries supply that history for the first few KB (C1.3, C1.4).
- *Window size vs decoder memory (RFC 8878; `zstd.h`).* Larger match windows raise ratio but force every decoder to allocate a buffer of at least `Window_Size`, so RFC 8878 recommends, for interoperability, that decoders support and encoders not exceed an 8 MB window, while stating that this is only a recommendation and that decoders may set higher or lower limits (C1.5–C1.7).

**Inferred why.** None needed beyond the authors' explicit statements.

**No stated rationale found.** Searching Zstandard's `README.md`, `lib/zstd.h` and RFC 8878 for `time[- ]?series` returned 0 hits; the Zstandard authors make no statement on layering Zstandard over delta-encoded or columnar data.

**Constraints.** Deployment model: general-purpose byte-stream compression library and CLI. Guarantees and failure model: RFC 8878 §3.1.1.1 specifies an optional 32-bit `Content_Checksum` for integrity verification and explicit `Window_Size` framing; crash/storage semantics are outside a byte-stream codec. History: designed at Facebook/Meta and standardized in IETF RFC 8878 (2021) to reach zlib-level ratios at real-time speed (C1.1). Benchmarks in `README.md` (zstd 1.5.7 `-1`: ratio 2.896, 510 MB/s compress, 1,550 MB/s decompress vs LZ4 2.101 / 675 / 3,850 and Snappy 2.089 / 520 / 1,500) are the authors' claims on the Silesia general-file corpus on a Core i7-9700K, not columnar tables.

**Costs and dissent.** Higher levels (`>= 20`) and larger windows raise encoder and decoder RAM and encoder CPU (`zstd.h`, C1.5–C1.6). DuckDB (A2), BtrBlocks (E3) and Prometheus Remote Write 2.0 (D1) cite Zstandard's CPU and block-size costs when choosing lighter encodings or Snappy.

---

### C2. LZ4 (`v1.11.1`)

Read 2026-12-04 (UTC). Sources: `lz4/lz4` tag `v1.11.1` (`README.md`, `doc/lz4_Frame_format.md`, `doc/lz4_Block_format.md`, `lib/lz4.h`).

**What it does.**

- Pure LZ77 byte-match codec with no entropy-coding stage, a maximum back-reference offset of 65,535 bytes (64 KiB window), a dynamic `acceleration` factor trading ratio for speed, and an `LZ4_HC` variant trading compression CPU for ratio while keeping identical decompression speed. The frame format offers independent blocks or linked blocks (64 KB, 256 KB, 1 MB, 4 MB).

Source: https://github.com/lz4/lz4/blob/v1.11.1/README.md (C2.1–C2.3)

> which trades compression ratio for faster speed.

> trading CPU time for improved compression ratio.

> All versions feature the same decompression speed.

Source: https://github.com/lz4/lz4/blob/v1.11.1/doc/lz4_Frame_format.md (C2.4)

> Block dependency improves compression ratio, especially for small blocks.
> On the other hand, it makes random access or multi-threaded decoding impossible.

Source: https://github.com/lz4/lz4/blob/v1.11.1/doc/lz4_Block_format.md (C2.5–C2.6)

> There is no entropy encoder back-end nor framing layer.

> The maximum `offset` value is 65535. 65536 and beyond cannot be coded.

Source: https://github.com/lz4/lz4/blob/v1.11.1/lib/lz4.h (C2.7)

>  * Increasing memory usage improves compression ratio, generally at the cost of speed.
>  * Reduced memory usage may improve speed at the cost of ratio, thanks to better cache locality.

**Stated why.**

- *Omitting entropy coding (LZ4 authors).* Deliberately omits an entropy stage to favor simplicity and speed (`lz4_Block_format.md` immediately after C2.5: "This design is assumed to favor simplicity and speed.").
- *Block independence vs linked blocks (LZ4 authors).* Linking blocks recovers ratio on small blocks at the cost of losing random access and parallel decoding (C2.4).
- *Hash-table memory knob (`lib/lz4.h`).* Increasing `LZ4_MEMORY_USAGE` improves ratio at the cost of speed, while reducing it improves speed via CPU cache locality (C2.7).

**Inferred why.** Because match offsets cannot exceed 65,535 bytes (C2.6), LZ4 cannot exploit byte repetitions spaced more than 64 KiB apart, limiting how much ratio it gains from very large blocks compared to Zstandard's multi-megabyte window (*Inferred*).

**No stated rationale found.** Searching LZ4's `README.md`, `doc/lz4_Frame_format.md`, `doc/lz4_Block_format.md` and `lib/lz4.h` for `time[- ]?series` and `uuid` returned 0 hits.

**Constraints.** Deployment model: general-purpose fast byte-stream compression library and CLI; `README.md` benchmarks (LZ4 default 2.112 ratio, 770 MB/s compress, 4,950 MB/s decompress; LZ4 HC `-9` 2.717, 40 MB/s, 4,800 MB/s) are the authors' claims on the Silesia corpus. Guarantees/failure model: frame checksums and independent-block decoding are optional format features; not further stated in the fetched files. History: omits an entropy coder by design for simplicity and speed (`lz4_Block_format.md`, C2.5).

**Costs and dissent.** Lower compression ratio than Zstandard (C1, B1) in exchange for low CPU and RAM-bandwidth-level decompression speed. *Dissenting comparables:* Zstandard (C1.1) targets zlib-level and higher compression ratios for real-time scenarios, and ClickHouse (B1.20) advises switching from `LZ4` to `ZSTD` when bandwidth is constrained or data egress incurs cost.

---

### C3. Snappy (`1.3.1`)

Read 2026-12-04 (UTC). Sources: `google/snappy` tag `1.3.1` (`README.md`, `format_description.txt`, `framing_format.txt`).

**What it does.**

- Pure LZ77 compressor with no entropy backend, working in 32 KiB matching blocks (no cross-block matches in the current compressor) and capping framed chunks at 65,536 uncompressed bytes.

Source: https://github.com/google/snappy/blob/1.3.1/README.md (C3.1)

> Snappy is a compression/decompression library. It does not aim for maximum compression, or compatibility with any other compression library; instead, it aims for very high speeds and reasonable compression. For instance, compared to the fastest mode of zlib, Snappy is an order of magnitude faster for most inputs, but the resulting compressed files are anywhere from 20% to 100% bigger.

Source: https://github.com/google/snappy/blob/1.3.1/format_description.txt (C3.2)

> Note that since the current Snappy compressor works in 32 kB blocks and does not do matching across blocks, it will never produce a bitstream with offsets larger than about 32768.

Source: https://github.com/google/snappy/blob/1.3.1/framing_format.txt (C3.3)

> in a chunk must be no longer than 65536 bytes. This allows consumers to easily use small fixed-size buffers.

**Stated why.**

- *Speed over ratio (Snappy authors, Google).* Explicitly accepts 20%–100% larger outputs than `zlib` fastest mode in exchange for roughly an order of magnitude higher speed (C3.1).
- *64 KiB framed chunk cap (Snappy authors).* Sized so consumers can decode using small fixed-size buffers (C3.3).

**Inferred why.** None needed beyond the authors' explicit statements.

**No stated rationale found.** Searching Snappy's `README.md`, `format_description.txt` and `framing_format.txt` for `time[- ]?series` and `uuid` returned 0 hits; Snappy's authors state nothing about columnar encodings.

**Constraints.** Deployment model: general-purpose fast compression library optimized primarily for 64-bit x86 (`README.md`); speeds (250 MB/s compress, 500 MB/s decompress on one Core i7 core) and ratios (1.5–1.7× plain text, 2–4× HTML, 1.0× already compressed) are the authors' claims on Google's own benchmark suite. History: developed inside Google (formerly called "Zippy") for petabyte-scale production use (`README.md`). Guarantees/failure model: bitstream format is stable across versions and the decompressor is designed not to crash on corrupted or malicious input (`README.md`).

**Costs and dissent.** Gives up 20%–100% file size relative to `zlib` fastest mode (C3.1), and Zstandard's benchmark table (C1) reports higher ratio at comparable speed. *Dissenting comparables:* Zstandard (C1.1) targets zlib-level or better ratios at real-time speed, and ClickHouse (B1.20) chooses `ZSTD` over faster codecs when bandwidth is constrained or egress costs matter. (Prometheus Remote Write 2.0, D1.11–D1.12 (preliminary tests), and Loki, D3.11, retain or recommend Snappy when receiver or query CPU dominates.)

---

## Group D: Pipelines that divide the compression choice

### D1. Prometheus (scrape, Remote Write 2.0, TSDB) and Gorilla (`v3.16.0`, `docs` `9124693ff7`, Remote Write 2.0 proposal `3d859218`, Gorilla VLDB 2015)

Read 2026-12-04 (UTC). Sources: Pelkonen et al. (VLDB 2015, Gorilla), `prometheus/prometheus` tag `v3.16.0`, `prometheus/docs` commit `9124693ff7c4fbd447c53af355dfd7c224a8f7c0`, `prometheus/proposals` commit `3d85921828eeee033fd71f8730a1638bc5307f4a`, `prometheus-junkyard/tsdb#93`, `prometheus-junkyard/tsdb#609`, `prometheus/prometheus#5865`.

**What it does.**

- **Scrape:** Client libraries expose raw metrics; HTTP handlers negotiate optional `gzip` or `zstd` only when requested by the scraper's `Accept-Encoding` (`enable_compression` default `true` in `scrape_config`).
- **Remote Write 2.0:** Senders intern repeated label strings into a per-request symbol table and MUST compress the HTTP body with block `snappy` (`remote_write_spec_2_0.md`).
- **TSDB storage:** The server's in-memory head appends samples into per-series chunks targeting `DefaultSamplesPerChunk = 120` samples (hard cap 1,024 bytes), encoding timestamps with Gorilla-style delta-of-delta (with widened millisecond buckets in `xor.go` and a byte-packed `xor2.go` option) and 64-bit floats with variable-bit-width XOR (`chunks.md`), with no general-purpose codec layered on top. A write-ahead log (WAL) holds raw uncompacted records with optional Snappy or Zstd compression (Snappy enabled by default since 2.20.0). Two-hour head blocks are flushed to disk and merged in background compaction into larger blocks spanning up to 10% of retention time (`docs/storage.md`).

Source: https://www.vldb.org/pvldb/vol8/p1816-teller.pdf (in quote order: D1.18, D1.1, D1.2, D1.3, D1.4)

> While Gorilla does work more efficiently if data are timestamped at regular intervals, it can handle arbitrary and changing intervals.

> We noticed that the vast majority of ODS data points arrived at a fixed interval. For instance, it is common for a time series to log a single point every 60 seconds. Occasionally, the point may have a time stamp that is 1 second early

> We have found that about 96% of all time stamps can be compressed to a single bit.

> Roughly 51% of all values are compressed to a single bit since the current and previous values are identical.

> One trade-off that is inherent in our encoding scheme is the time span over which the compression algorithm operates. Using the same encoding scheme over larger time periods allows us to achieve better compression ratios. However, queries that wish to read data over a short time range might need to expend additional computational resources on decoding data. Figure 6 shows the average compression ratio for the time series stored in ODS as we change the block size. One can see that blocks that extend longer than two hours provide diminishing returns for compressed size. A two-hour block allows us to achieve a compression ratio of 1.37 bytes per data point.

Source: https://github.com/prometheus/prometheus/blob/v3.16.0/tsdb/docs/format/chunks.md (D1.5)

> * `ts_n_dod` is the “delta of deltas” of timestamps, i.e. (`ts_n` – `ts_n-1`) – (`ts_n-1` – `ts_n-2`).

Source: https://github.com/prometheus/prometheus/blob/v3.16.0/tsdb/chunkenc/xor.go (D1.6)

> 		// Gorilla has a max resolution of seconds, Prometheus milliseconds.

Source: https://github.com/prometheus/prometheus/blob/v3.16.0/tsdb/chunkenc/xor2.go (D1.7)

> // and byte-packed dod encoding for efficient appending. It also has an extra

Source: https://github.com/prometheus-junkyard/tsdb/issues/93 (D1.8)

> The XOR encoding reaches good comression at 30 samples, near-ideal at 60, and certainly ideal at about 120 (c.f. http://www.vldb.org/pvldb/vol8/p1816-teller.pdf, page 1820).

Source: https://github.com/prometheus/docs/blob/9124693ff7c4fbd447c53af355dfd7c224a8f7c0/docs/specs/prw/remote_write_spec_2_0.md (D1.9–D1.10)

> Senders MUST use the `snappy` value. Receivers MUST support `snappy` compression. New, optional compression algorithms might come in 2.x or beyond.

> The `io.prometheus.write.v2.Request` Protobuf Message is designed to [intern all strings](https://en.wikipedia.org/wiki/String_interning) for the proven additional compression and memory efficiency gains on top of the standard compressions.

Source: https://github.com/prometheus/proposals/blob/3d85921828eeee033fd71f8730a1638bc5307f4a/proposals/2024-04-09_remote-write-20.md (D1.11–D1.13, D1.19, D1.17)

> * Other compressions yield better compression ratios ([up to 40% sometimes, notably `zstd` and `s2`](https://github.com/prometheus/prometheus/issues/13105#issuecomment-1833164085)), but the CPU and memory penalty (2-7% in some tests, but we have to repeat them) on receiving end could be considered harmful.

> adding receiving-side expensive compression as a must, will move the SaaS cost from one part (e.g. egress cost) to server side (SaaS compute), making it necessary to potentially change pricing etc.

> Interning allows us to avoid stateful protocol which can hinder adoption. Stateful protocols are harder to use, mainly because it's not trivial to scale them on both client and receiver sides for certain use cases (you need to maintain some state e.g. TCP stickiness).

> The other argument for keeping Snappy as mandatory, is that it allows easy adaptability, since all implementations already have it for PRW 1.0.

> While the snappy compression we use was already fast, by interning the strings data prior to compression we significantly reduce the amount of time we need to spend on compression. And as an end result, we saw as much as 60% reduction in the network wire bytes.

**Stated why.**

- *Why Gorilla delta-of-delta and XOR work, and why blocks cap at two hours (Pelkonen et al., VLDB 2015).* Fixed scrape intervals make second-order timestamp deltas mostly zero (authors' claim on Facebook ODS: ~96% of timestamps take 1 bit, ~51% of values are identical and take 1 bit, 1.37 bytes/point overall against 16-byte raw pairs), and blocks beyond two hours yield diminishing ratio returns while forcing short-range queries to expend extra CPU decoding data (D1.1–D1.4).
- *Why 120 samples per chunk (Fabian Reinartz, `fabxc` [CONTRIBUTOR], TSDB author, `tsdb#93`).* Citing Gorilla's curve, XOR reaches ideal compression around 120 samples (D1.8).
- *Why millisecond buckets and byte-packed XOR2 (Prometheus maintainers).* Millisecond timestamps widen deltas relative to Gorilla's seconds (D1.6), and `xor2` byte-aligns delta-of-delta bins for append speed (D1.7).
- *Why Remote Write 2.0 keeps Snappy and uses stateless string interning (Prometheus / Grafana proposal authors).* Stronger wire codecs (`zstd`, `s2`) offered up to 40% better ratio in tests (authors' claim; the passage names no dataset) but raised receiver CPU and memory (2–7% in tests the authors say they must repeat; the passage names no dataset, D1.11), which skeptics argued would move cost to receivers / SaaS compute, pending benchmarks on the final wire format (D1.12); Snappy also stays mandatory because PRW 1.0 implementations already support it (D1.19); per-request string interning yielded as much as 60% fewer wire bytes and less compression time (authors' claim; the passage names no dataset, D1.17) without requiring stateful streams (D1.11–D1.13).

**Inferred why.** Compressing into chunks at append time in Gorilla and Prometheus TSDB keeps the live in-memory working set small enough for an in-memory cache or multi-hour head block (*Inferred*; the papers and docs describe per-point append compression without isolating a single sentence on why append-time rather than flush-time).

**No stated rationale found.**
- `tsdb/docs/format/wal.md` and `docs/storage.md` (`v3.16.0`) give no reason why the original WAL was uncompressed (`prometheus-junkyard/tsdb#609`, author's claim on unnamed "test clusters", states Snappy leaves the WAL "half the size with minimal increase in CPU", and `docs/storage.md` repeats the halving rule of thumb without naming a dataset).
- `prometheus/docs` Remote Write 1.0 gives no rationale for Snappy.

**Constraints.** Time-series metric store (fixed 64-bit float values + millisecond timestamps per labelled series) where a server scrapes or receives HTTP pushes from many exporters and runs compaction locally. Guarantees, failure model and history: the in-memory head block is secured against crashes by replaying a local WAL (`docs/storage.md`, single-node local durability, non-clustered); Prometheus v2 replaced v1's per-chunk speculative encoding and LevelDB index with a single XOR encoding and per-block index (`prometheus#5865`).

**Costs and dissent.**
- Dropping Prometheus v1's per-chunk adaptive encodings (constant, integer double-delta, raw for random) in favour of a single XOR encoding in v2 drew maintainer and operator reports in `prometheus#5865` (e.g. `beorn7` [CONTRIBUTOR], noting v1 series files barely compressed further under general codecs and recalling cases where v2 grew larger, and `bboreham` [MEMBER] reporting ~20% larger data in Cortex going from v1 `varbit` to v2 `xor`, balanced by 30% fewer chunks):

  Source: https://github.com/prometheus/prometheus/issues/5865#issuecomment-490061054 (D1.14–D1.15)

  > - If the samples look like random numbers, no double delta encoding is used at all. The samples are saved as is as every attempt of compression will just be overhead in terms of both computation and space.

  > If needed, the change of encoding could be included at the block compaction step, i.e. always start with vanilla-Gorilla as we have it now and then analyze the data during compaction, picking other encodings for series that are only integers or even constant.

  Source: https://github.com/prometheus/prometheus/issues/5865#issuecomment-491261934 (D1.16)

  > Anecdote from our Cortex installation: changing from v1 `varbit` to v2 `xor` the data got something like 20% bigger.

- Compacted output temporarily coexists with its input blocks on disk, briefly exceeding `storage.tsdb.retention.size` (`docs/storage.md`), and `tsdb#236` tested merging chunks from 120 to 480 samples at compaction and closed it as not worth the complexity.
- *Dissenting comparables:* OTel Arrow (D2.8, D2.14) chooses stateful gRPC streams, independent table sorting and Zstd over stateless Snappy to cut WAN transfer cost; ClickHouse (B1.20) switches from fast codecs to `ZSTD` when bandwidth or egress costs constrain the wire; and ALP (A2.27, A2.44) replaces Gorilla-style XOR with vectorized decimal-to-integer encoding to avoid bit-level branching that prevents SIMD.

---

### D2. OpenTelemetry (OTLP, SDK, Collector, OTel Arrow / OTAP) (`v1.11.1`, `v1.63.0`, `v0.166.0`, `otel-arrow` `de4b0fa0`, F5/Quérel 2023)

Read 2026-12-04 (UTC). Sources: `opentelemetry-proto` `v1.11.1`, `opentelemetry-specification` `v1.63.0` (including OTEP 0156), `opentelemetry-collector` `v0.166.0`, `otel-arrow` commit `de4b0fa000ece223a1cbcaf13e1c4de16c594205`, `opentelemetry.io` commit `1bd13789862174c89d11afd31d3f655de3cd16c9` (2024 and 2026 OTel Arrow posts), Laurent Quérel (F5, 2023 Arrow blog), and `opentelemetry-specification` PR `#3385` comment `discussion_r1164714981`.

**What it does.**

- **OTLP / SDK:** Servers MUST accept `none` and `gzip`; the client chooses whether to compress, and the exporter spec leaves the default to each language SIG (`OTEL_EXPORTER_OTLP_COMPRESSION`). The trace SDK's batch processor defaults to 512 spans, 5,000 ms delay, 2,048 queue capacity (`specification/trace/sdk.md`).
- **Collector batch processor:** Runs in the collector after `memory_limiter` with defaults `send_batch_size = 8192` and `timeout = 200ms`. When batching per client metadata key (e.g. tenant), each key holds a separate pending batch.
- **OTel Arrow / OTAP (OTEP 0156, `otap-spec.md`):** Converts telemetry into multi-table Apache Arrow IPC batches over stateful gRPC streams (sharing schemas and dictionaries across batches), defaulting to Arrow IPC-level `ZSTD`, splitting hierarchies into independent tables so each can be sorted separately, omitting all-null optional columns, delta-encoding `id`/`parent_id`/`scope_id`, and using adaptive optimistic dictionaries that widen or revert to plain on cardinality overflow (default threshold `2^16`). Phase 1 targets collector-to-collector transport at the edge of a client environment; Phase 2 extends Arrow inside the collector pipeline.

Source: https://github.com/open-telemetry/opentelemetry-proto/blob/v1.11.1/docs/specification.md (D2.1)

> All server components MUST support the following transport compression options:
>
> * No compression, denoted by `none`.
> * Gzip compression, denoted by `gzip`.

Source: https://github.com/open-telemetry/opentelemetry-specification/blob/v1.63.0/specification/protocol/exporter.md (D2.2)

> **[3]**: If no compression value is explicitly specified, SIGs can default to the value they deem most useful among the supported options. This is especially important in the presence of technical constraints, e.g. directly sending telemetry data from mobile devices to backend servers.

Source: https://github.com/open-telemetry/opentelemetry-collector/blob/v0.166.0/processor/batchprocessor/README.md (in quote order: D2.3, D2.4, D2.18)

> batches. Batching helps better compress the data and reduce the number of

> therefore substantially increase the amount of memory dedicated to

> The batch processor should be defined in the pipeline after the `memory_limiter` as well as any sampling processors. This is because batching should happen after any data drops such as sampling.

Source: https://github.com/open-telemetry/opentelemetry-specification/blob/v1.63.0/oteps/0156-columnar-encoding.md (D2.5–D2.9)

> well for small batches (<50 entries) but, as the analytical database industry has shown, a "column-oriented"

> Based on community feedback, many companies want to reduce the cost of transferring telemetry data over the internet. By adding a collector that acts as a point of integration and traffic conversion at the edge of a client environment, we can take advantage of the columnar format to eliminate redundant data and optimize the compression ratio.

> By default, ZSTD compression is enabled at the Arrow IPC level in order to benefit from the best compression

> types, was not adopted mainly due to the inability to sort each level of the OTel hierarchy independently.

> Parquet is not designed as an in-memory format optimized for online data processing.

Source: https://github.com/open-telemetry/otel-arrow/blob/de4b0fa000ece223a1cbcaf13e1c4de16c594205/docs/otap-spec.md (D2.10–D2.11)

> By encoding these patterns explicitly we create long runs of small integers

> columns are always nullable in the Arrow schema and SHOULD be omitted entirely

Source: https://github.com/open-telemetry/opentelemetry.io/blob/1bd13789862174c89d11afd31d3f655de3cd16c9/content/en/blog/2024/otel-arrow-production/index.md (D2.12)

> Larger batches generally achieve better compression, but this improvement comes at a cost. Larger batches require more memory, use more CPU, and add network and CPU latency to a pipeline, so these factors have to be balanced.

Source: https://github.com/open-telemetry/opentelemetry.io/blob/1bd13789862174c89d11afd31d3f655de3cd16c9/content/en/blog/2026/otel-arrow-phase-2/index.md (D2.13)

> The second observation shows that at 400K logs/sec, larger batches reduce CPU

Source: https://arrow.apache.org/blog/2023/06/26/our-journey-at-f5-with-apache-arrow-part-2/ (D2.14–D2.16)

> Employing a broad and very general schema that covers all cases is usually more memory-intensive. This is because, for most implementations, a column without value still continues to consume memory space. Likewise, a column with dictionary encoding that indexes a uint64 will occupy four times more memory than the same column with a dictionary encoding based on a uint8.

> According to our observations, the choice of a good sort generally improves the compression ratio by a factor of 1.5 to 8.

> When sorting is enabled, the OTel Arrow protocol outperforms the reference by a factor ranging from 4.94 to 7.21 times!

Source: https://github.com/open-telemetry/opentelemetry-specification/pull/3385#discussion_r1164714981 (D2.17)

> If ObservedTimestamp is set exactly to the same value as Timestamp it will likely also compress reasonably well on the wire.

**Stated why.**

- *Why each SDK picks its own default (OpenTelemetry spec).* If no value is set, SIGs may default to whichever supported option they find most useful, "especially important in the presence of technical constraints", such as mobile devices sending straight to backends (D2.2). The spec states no reason for leaving the choice to the client rather than the collector or receiver.
- *Why collector batches for compression (Collector maintainers).* Larger batches compress better and reduce outgoing requests (D2.3); placing the batch processor after `memory_limiter` and sampling is justified so that batching happens after any data drops (D2.18).
- *Why columnar conversion sits at the edge collector and splits tables for sorting (OTEP 0156 authors; Laurent Quérel, F5).* Row-oriented OTLP suits small batches (`< 50` entries), whereas large batches at an edge collector benefit from columnar layout to cut internet transfer costs (D2.5, D2.6); splitting the hierarchy into separate tables lets each table be sorted independently, which Quérel reports improves ratio 1.5–8× and lifts total gain over OTLP+ZSTD from 1.40–1.67× unsorted to 4.94–7.21× sorted (authors' claim on F5 trace/metric batches, D2.8, D2.15, D2.16). Adaptive schemas avoid memory spent on absent columns and oversized dictionary indexes (D2.14). Arrow is chosen over Parquet on the wire because Parquet is not designed for online in-memory processing (D2.9).
- *Duplicated timestamp remark (`tigrannajaryan` [MEMBER], PR `#3385`).* Answering an objection that setting `ObservedTimestamp` equal to `Timestamp` wastes bytes, the maintainer noted an identical value will likely compress reasonably well on the wire (D2.17).

**Inferred why.** Keeping columnar conversion, sorting and stateful dictionary streams in the edge collector rather than the instrumented application SDK avoids per-process stream state and memory overhead inside application hosts (*Inferred*; OTEP 0156 motivates the edge collector by transfer cost without explicitly ruling out SDK conversion).

**No stated rationale found.** `opentelemetry-proto` `docs/specification.md`, `exporter.md` and `trace/sdk.md` state no rationale for choosing `gzip` as the sole specified OTLP codec, give no compression level or SDK CPU/memory cost, state no reason why compression is chosen by the client rather than a collector or receiver, and never tie SDK batch size (512) to compression.

**Constraints.** Multi-hop telemetry pipeline (in-process SDK → local/edge collector → remote collector/backend) optimizing wide-area network bandwidth and collector throughput. History and failure model: Phase 2 Rust OTAP engine is marked incubating ("production workloads are not recommended at this stage") and propagates delivery acknowledgements with backpressure (2026 OTel Arrow Phase 2 blog post); Collector `batchprocessor` failure/durability semantics are not stated in the fetched `batchprocessor/README.md`.

**Costs and dissent.**
- Batching per metadata/tenant key multiplies pending-batch memory in the collector (D2.4).
- Very small batches (~10 spans) make Arrow schema overhead prohibitive (`phase1-overview.md`), and larger batches trade memory, latency and CPU (D2.12)—though the 2026 Phase 2 post reports larger batches *reduced* CPU at a fixed 400K logs/sec rate (21% at 256 logs/batch to 7.8% at 4,096; authors' claim on a synthetic generator of ~300-byte logs, D2.13), illustrating that batch CPU cost depends on whether work is measured per batch or at fixed throughput.
- *Dissenting comparable:* Prometheus Remote Write 2.0 (D1.13) explicitly rejects stateful streams and per-stream dictionaries in favor of stateless per-request string interning because stateful protocols hinder adoption and scaling (TCP stickiness).

---

### D3. Grafana Loki (`v3.7.11`)

Read 2026-12-04 (UTC). Sources: `grafana/loki` tag `v3.7.11` (`configuration.md`, `bp-configure.md`, `bp-labels.md`, `2021-01-Ordering-Constraint-Removal.md`, `loki-http-api.md`).

**What it does.**

- Clients push Snappy-compressed Protobuf (or gzipped JSON) to Loki's HTTP API (`loki-http-api.md`).
- Ingesters append incoming log lines per label stream into an **uncompressed head block** in RAM, cut head blocks at `chunk_block_size` (default 256 KiB uncompressed) and compress each cut block with `chunk_encoding` (default `gzip`; options `none`, `gzip`, `lz4-64k`, `snappy`, `zstd`), flushing a chunk to object storage around `chunk_target_size` (default 1.5 MiB compressed; `bp-labels.md` mentions 1 MiB, an internal docs discrepancy).
- Since the 2021 ordering-constraint removal, head blocks accept out-of-order writes and re-order cut blocks like merge-sort before flush.

Source: https://github.com/grafana/loki/blob/v3.7.11/docs/sources/shared/configuration.md (D3.1)

> # is exceeded the head block will be cut and compressed inside the chunk.

Source: https://github.com/grafana/loki/blob/v3.7.11/docs/sources/configure/bp-configure.md (D3.2–D3.3, D3.11–D3.12)

> The default `chunk_encoding` is `gzip`, which compresses well but is comparatively slow, and can cause slow query responses under load.

> `Snappy` is a recommended override for `chunk_encoding` in higher-throughput environments. It performs much better than `gzip` for speed, but it is not as efficient in storage.

> `LZ4` is a good compromise of speed and compression performance. While compression is slightly slower than `snappy`, the compression ratio is higher, resulting in smaller chunks in object storage.

> Lots of small, unfilled chunks negatively affect Loki. The team is always working to improve this and may consider a compactor to improve this in some situations.

Source: https://github.com/grafana/loki/blob/v3.7.11/docs/sources/get-started/labels/bp-labels.md (D3.4–D3.5)

> Too many label value combinations leads to too many streams. The penalties for that in Loki are a large index and small chunks in the store, which in turn can actually reduce performance.

> What you want to avoid is splitting a log file into streams, which result in chunks getting flushed because the stream is idle or hits the max age before being full.

Source: https://github.com/grafana/loki/blob/v3.7.11/docs/sources/community/design-documents/2021-01-Ordering-Constraint-Removal.md (D3.6–D3.10)

> Many of these illustrate the adversity between _ordering_ and _cardinality_.

> 1) We can store much more data in memory because each block is compressed after being cut from a head block.

> - Implement order-agnostic blocks + increase memory usage by compression_ratio: Deemed unacceptable due to TCO (total cost of ownership).

> - Implement order-agnostic blocks + flush chunks more frequently: Deemed unacceptable due to negatively increasing the index and the number of chunks requiring merge during reads.

> In Loki, this corresponds to the stream’s head block, which is uncompressed.

**Stated why.**

- *Codec trade on read load (Loki maintainers).* `gzip` compresses well but slows queries under load (D3.2); maintainers recommend `snappy` for higher-throughput environments despite lower storage efficiency (D3.11) and describe `LZ4` as a compromise between speed and smaller object-storage chunks (D3.12).
- *Compressing blocks in memory vs uncompressed head (Owen Diehl, Grafana Labs, 2021 design doc).* Compressing each cut block lets ingesters hold far more data in RAM (rejecting an uncompressed order-agnostic alternative on TCO grounds and rejecting more-frequent flushes because they bloat the index and chunk merges, D3.7–D3.9).
- *Ordering vs label cardinality (Diehl 2021; `bp-labels.md`).* Enforcing strict in-order arrival drove users to add high-cardinality labels (like `invocation_id`) to separate streams, which shatters chunks into tiny underfilled objects and bloats the index (D3.4–D3.6).

**Inferred why.** Leaving the active head block uncompressed allows inserting out-of-order lines into sorted position before cutting and compressing blocks, though the design doc states only that the head block is uncompressed (D3.10) (*Inferred*).

**No stated rationale found.** `loki-http-api.md` gives no rationale for Snappy on the push API; the design doc does not claim that out-of-order writes lower chunk compression ratio (cut blocks are sorted before compression); and `bp-labels.md` blames small chunks for index size and query overhead rather than stating a compression-ratio drop.

**Constraints.** Stream-oriented log store where each unique label tuple creates an independent stream/chunk in ingester RAM and object storage, with no chunk-rewriting compactor documented in `bp-configure.md` (D3.3). History: originally enforced strict in-order arrival until the 2021 ordering-constraint removal balanced memory TCO against cardinality pressure (D3.6, D3.8). Guarantees/failure model beyond ingester RAM buffering and flush-time re-ordering: not stated in the fetched Loki files.

**Costs and dissent.** Accepting out-of-order writes replaces O(1) append with O(log n) insertion, overlapping blocks requiring read-time scans, and flush-time re-sorting; `gzip` hurts query latency under load (D3.2). *Dissenting comparable:* Grafana Tempo (D6.4) writes columnar Parquet blocks directly at the ingester and relies on a compactor to merge small blocks into larger ones rather than flushing stream-oriented text chunks without chunk compaction.

---

### D4. Apache Kafka (`4.4.0`, KIP-390)

Read 2026-12-04 (UTC). Sources: `apache/kafka` tag `4.4.0` (`docs/design/design.md`, `ProducerConfig.java`, `TopicConfig.java`) and accepted proposal KIP-390 (Dongjin Lee, updated 2024-05-21).

**What it does.**

- Producers accumulate records into batches (`batch.size` default 16 KiB, `linger.ms` default 5 ms) and compress each full batch (`compression.type` default `none`; options `gzip`, `snappy`, `lz4`, `zstd`, with configurable per-codec compression levels since KIP-390).
- Brokers decompress incoming batches to validate record counts/metadata, then append the **already-compressed batch bytes** verbatim to the log when topic `compression.type` is `producer` (or matches the producer's codec, even if the producer's level differs per KIP-390), and serve those same compressed bytes to consumers. If the topic enforces a different codec, the broker recompresses.

Source: https://github.com/apache/kafka/blob/4.4.0/docs/design/design.md (D4.1–D4.2, D4.7)

> To avoid this we employ a standardized binary message format that is shared by the producer, the broker, and the consumer (so data chunks can be transferred without modification between them).

> this can lead to very poor compression ratios as much of the redundancy is due to repetition between messages of the same type (e.g. field names in JSON or user agents in web logs or common string values). Efficient compression requires compressing multiple messages together rather than compressing each message individually.

> The broker decompresses the batch in order to validate it. For example, it validates that the number of records in the batch is same as what batch header states. This batch of messages is then written to disk in compressed form. The batch will remain compressed in the log and it will also be transmitted to the consumer in compressed form.

Source: https://github.com/apache/kafka/blob/4.4.0/clients/src/main/java/org/apache/kafka/clients/producer/ProducerConfig.java (D4.3–D4.4)

> Compression is of full batches of data, so the efficacy of batching will also impact the compression ratio (more batching means better compression).

> not all memory the producer uses is used for buffering. Some additional memory will be used for compression

Source: https://cwiki.apache.org/confluence/display/KAFKA/KIP-390%3A+Support+Compression+Level (D4.5–D4.6)

> Basically, CPU (running time) and I/O (compressed size) are trade-offs in compression.

> If the producer used a different compression level, records are not recompressed. otherwise the broker recompresses the records with specified compression codec and level.

**Stated why.**

- *Producer-side batch compression (Kafka design doc; `ProducerConfig`).* Most redundancy lies *across* messages of the same type (JSON field names, user agents, common string values), so per-message compression yields poor ratios (D4.1); compressing whole batches at the producer uses one shared binary format across producer, broker log and consumer to avoid byte copying (D4.2, D4.3, D4.7).
- *Configurable compression level (Dongjin Lee, KIP-390).* Lets each workload tune CPU vs compressed size (author's claim on a 16-node AKS cluster: up to 156% higher producer message/sec, D4.5).

**Inferred why.** None needed beyond the authors' explicit statements.

**No stated rationale found.** `TopicConfig.java` and `design.md` do not quantify the CPU cost of broker recompression, and KIP-390 states that a level mismatch does not trigger broker recompression (D4.6) without stating why.

**Constraints.** Append-only partitioned message broker handling byte-opaque records (not columnar), prioritizing network bandwidth and zero-copy broker transfer. Guarantees and failure model: producers choose their durability acknowledgement level (`design.md`, lines 187–195), resend on unacknowledged commits (at-least-once before 0.11.0.0; transactional/exactly-once options since), and Kafka relies on broker replication rather than producer-side local disk persistence.

**Costs and dissent.** Larger `batch.size` allocates buffer memory eagerly and compression uses extra producer RAM (D4.4); increasing `linger.ms` adds publish latency (`ProducerConfig`: "analogous to Nagle's algorithm in TCP"); brokers still pay decompression CPU to validate incoming batches (D4.2). *Dissenting comparables:* OTel Arrow (D2.6) converts telemetry to a columnar layout at an edge collector rather than compressing opaque row-oriented messages at the producer, and Prometheus Remote Write 2.0 (D1.13) keeps stateless per-request Snappy + interning to protect receiver CPU and avoid stateful scaling overhead.

---

### D5. Apache Iceberg (`apache-iceberg-1.12.0`)

Read 2026-12-04 (UTC). Sources: `apache/iceberg` tag `apache-iceberg-1.12.0` (`format/spec.md`, `docs/docs/configuration.md`, `docs/docs/maintenance.md`, `docs/docs/spark-procedures.md`).

**What it does.**

- Iceberg is a table format over Parquet/ORC/Avro files. Table properties configure the writer's Parquet settings: `write.parquet.compression-codec` (default `zstd`), `write.parquet.row-group-size-bytes` (default 128 MB), `write.parquet.dict-size-bytes` (default 2 MB), `write.target-file-size-bytes` (default 512 MB), per-column dictionary toggles, and optional `write.parquet.shred-variants` (off by default; inferred per file from buffered rows).
- A table may declare a default sort order, and each data file records its actual `sort_order_id` in manifests, but writers are explicitly allowed to skip sorting on write (e.g. streaming ingestion). Separate maintenance jobs (`rewriteDataFiles`) later compact small files via `binpack`, `sort` or `zorder`.

Source: https://github.com/apache/iceberg/blob/apache-iceberg-1.12.0/format/spec.md (D5.1)

> Writers should use this default sort order to sort the data on write, but are not required to if the default order is prohibitively expensive, as it would be for streaming writes.

Source: https://github.com/apache/iceberg/blob/apache-iceberg-1.12.0/docs/docs/configuration.md (D5.2)

> When true, variant columns are written with shredded Parquet encoding for improved query performance. Each data file infers its shredded layout independently from its own buffered rows, so files in the same snapshot may shred different fields

Source: https://github.com/apache/iceberg/blob/apache-iceberg-1.12.0/docs/docs/maintenance.md (D5.3)

> More data files leads to more metadata stored in manifest files, and small data files causes an unnecessary amount of metadata and less efficient queries from file open costs.

**Stated why.**

- *Allowing unsorted streaming writes (Iceberg spec).* Sorting at streaming ingest can be prohibitively expensive, so the format records each file's actual sort order and defers sorting to offline maintenance (D5.1).
- *Why compaction exists (Iceberg docs).* Streaming writers emit small files that bloat manifests and slow queries with file-open overhead (D5.3).

**Inferred why.** None needed beyond the authors' statements.

**No stated rationale found.**
- Searching all four fetched Iceberg files (`spec.md`, `configuration.md`, `maintenance.md`, `spark-procedures.md`) returned 0 hits for `time[- ]?series`.
- Neither `spec.md`, `maintenance.md`, nor `spark-procedures.md` states a compression-ratio benefit for sorting or Z-ordering (both are justified by read performance / min-max split pruning), and `configuration.md` states no rationale for defaulting `write.parquet.compression-codec` to `zstd` or row groups to 128 MB.

**Constraints.** Lakehouse metadata layer over immutable cloud object-storage files, decoupled from both producing applications and execution engines (Spark, Trino, Flink, etc.). Guarantees and failure model: atomic metadata-file swaps provide serializable snapshot isolation (`spec.md`, lines 70, 84–92), so readers always see a committed snapshot and concurrent/failed writers never expose partial files. History: table-format design history not stated in the fetched `spec.md`, `configuration.md`, `maintenance.md` and `spark-procedures.md`.

**Costs and dissent.** Compaction and sort/Z-order rewrites consume separate batch-engine compute (`spark-procedures.md`), and per-file variant shredding buffers rows in writer RAM (`write.parquet.variant-inference-buffer-size`, D5.2). *Dissenting comparables:* ClickHouse (B1.1) sorts every part by its primary key on insert to exploit contiguous patterns, and BigQuery Capacitor (B4.4) reorders rows at load time using a bounded approximation model.

---

### D6. Grafana Tempo (`v3.1.1`)

Read 2026-12-04 (UTC). Sources: `grafana/tempo` tag `v3.1.1` (`2022-04 Parquet.md`, `2023-05 vParquet3.md`, `configuration/_index.md`, `configuration/parquet.md`, `operations/compaction.md`).

**What it does.**

- Tempo's ingester writes Parquet blocks directly at flush time (default row group target 100 MB), using `LZ4` on all columns, dictionary encoding on repetitive string columns (and `zstd` blob columns instead of dictionary for high-cardinality or long strings such as stack traces or UUIDs in `parquet.md`), delta encoding on nanosecond timestamps/durations, RLE on rarely populated zero columns, a nested trace schema (with event attributes as JSON strings), and configurable dedicated attribute columns.
- The compactor merges groups of small Parquet blocks into larger blocks, but **only** merges blocks sharing the exact same compaction window, data encoding, format version and dedicated column configuration (`compaction.md`).

Source: https://github.com/grafana/tempo/blob/v3.1.1/docs/design-proposals/2022-04%20Parquet.md (D6.1–D6.4, D6.7)

> We chose the nested schema for several reasons. (a) The block size is much smaller for the nested schema. This is due to the high data duplication incurred when flattening resource-level attributes such as service.name to each individual span.

> Storing event attributes this way reduces the block size ~16% for our dataset, which is huge.

> 2. Dictionary encoding - Enable on all string columns (including byte array ParentSpanID). Most strings are very repetitive so this works well to optimize storage size.  However we can greatly speed up search by inspecting the dictionary first and eliminating pages with no matches.

> 4. Rarely used columns such as DroppedAttributesCount - These columns are usually all zeroes, RLE works well.

> * Creating blocks: The ingester will write and flush parquet-formatted blocks. The compactor will only compact like-encoded-blocks, i.e. parquet to parquet. This seems better than having the ingester continue to flush proto and the compactor to convert them.

Source: https://github.com/grafana/tempo/blob/v3.1.1/docs/sources/tempo/configuration/_index.md (D6.8)

> # an estimate of the number of bytes per row group when cutting Parquet blocks. lower values will
> #  create larger footers but will be harder to shard when searching.

Source: https://github.com/grafana/tempo/blob/v3.1.1/docs/sources/tempo/configuration/parquet.md (D6.5)

> High-cardinality or high-length string attributes (for example, stack traces or UUIDs) can use `zstd` compression instead of dictionary encoding for better efficiency.

Source: https://github.com/grafana/tempo/blob/v3.1.1/docs/sources/tempo/operations/compaction.md (D6.6)

> Blocks are only compacted with other blocks that share the same compaction window, data encoding, format version, and dedicated column configuration.

**Stated why.**

- *Per-column choices (Tempo maintainers, 2022 Parquet proposal & `parquet.md`).* Dictionary encoding compresses repetitive strings and speeds page-skipping searches (D6.2); `zstd` replaces dictionary on high-cardinality or long strings like UUIDs and stack traces (D6.5); RLE collapses mostly-zero columns (D6.3); keeping a nested trace schema avoids duplicating resource attributes across spans (D6.1); storing unqueried event attributes as JSON strings cut block size ~16% (authors' claim "for our dataset", D6.7).
- *Ingester writes Parquet directly (Tempo proposal).* The proposal states a preference ("This seems better than having the ingester continue to flush proto and the compactor to convert them", D6.4) without stating why it is better.
- *Row group size (`configuration/_index.md`).* Smaller row groups create larger footers and are harder to shard during search (D6.8).

**Inferred why.** None needed beyond the authors' explicit statements.

**No stated rationale found.** The fetched Tempo proposals and compaction docs do not state why writing Parquet directly at the ingester is better than compactor-side conversion (D6.4), do not state a row sort order for Parquet blocks, and do not state whether compaction re-sorts rows or re-cuts row groups.

**Constraints.** Distributed trace store writing immutable Parquet blocks to object storage with dedicated ingester and compactor services. History: transitioned from Protobuf-flushed blocks to Parquet blocks (`2022-04 Parquet.md`) and evolved per-attribute dedicated columns in `vParquet3` (`2023-05 vParquet3.md`). Guarantees/failure model: not stated in the fetched Tempo design proposals and compaction docs.

**Costs and dissent.** Changing per-column dedicated-attribute or encoding config splits blocks into separate compaction groups that cannot be merged together (`compaction.md`, D6.6; `2023-05 vParquet3.md`: "Compactor treats different configs as different encodings"). *Dissenting comparable:* OTel Arrow (D2.8) rejected a nested single-table representation specifically because nesting prevented sorting each level of the telemetry hierarchy independently.

---

## Group E: Comparables that chose otherwise

### E1. Apache Arrow columnar format and IPC (`apache-arrow-26.0.1`, `arrow-site` `3676bf1c00`, ARROW-300)

Read 2026-12-04 (UTC). Sources: `apache/arrow` tag `apache-arrow-26.0.1` (`Columnar.rst`), `apache/arrow-site` commit `3676bf1c00ab01eda5d5240101c30d0e0890244d` (`faq.md`), PR `#6707` and issue `#15325` (migrated ARROW-300).

**What it does.**

- Arrow defines an in-memory and IPC columnar format laid out uncompressed in CPU-native buffers by default, offering O(1) random access and zero-copy memory mapping. It provides only two space-saving layouts (dictionary encoding and run-end encoding, which gives O(log n) binary-search random access) plus optional per-buffer IPC compression with `lz4` frame or `zstd` (allowing individual buffers to stay uncompressed with length `-1`).

Source: https://github.com/apache/arrow-site/blob/3676bf1c00/faq.md (E1.1–E1.3)

> Parquet is a storage format designed for maximum space efficiency, using advanced compression and encoding techniques.  It is ideal when wanting to minimize disk usage while storing gigabytes of data, or perhaps more. This efficiency comes at the cost of relatively expensive reading into memory,

> compressed but laid out in natural format for the CPU, so that data can be accessed at arbitrary places at full speed.  (However, Arrow does provide a limited set of options for increasing space efficiency, including dictionary encoding, run-end encoding, and buffer compression.)

> Parquet files are often much smaller than Arrow IPC files because of the columnar data compression strategies that Parquet uses. If your disk storage or network is slow, Parquet may be a better choice even for short-term storage or caching.

Source: https://github.com/apache/arrow/blob/apache-arrow-26.0.1/docs/source/format/Columnar.rst (E1.4–E1.5)

> should avoid using buffer compression. Double compression typically worsens performance and does not substantially improve compression ratios.

> This allows relatively efficient random access from a logical index using binary search.

Source: https://github.com/apache/arrow/issues/15325#issuecomment-1377493433 (E1.6)

> It may make sense to limit to compressors designed for fast decompression performance: snappy, zstd, lz4.

Source: https://github.com/apache/arrow/issues/15325#issuecomment-1377493439 (E1.8)

> High compression ratios probably only make sense once you have cross-datacenter traffic.

Source: https://github.com/apache/arrow/issues/15325#issuecomment-1377493476 (E1.7)

> If you add compression (either column-wise or whole-file level), you cannot memorymap it anymore.

**Stated why.**

- *Giving up compression for zero-decode CPU access (Arrow project FAQ).* Arrow explicitly trades disk/wire space efficiency away so data can be read without decoding and accessed at arbitrary indices at CPU speed; where disk or network is slow, the FAQ points to Parquet (E1.1–E1.3).
- *Why run-end instead of run-length encoding (Arrow spec).* Storing cumulative run ends preserves O(log n) binary-search random access (E1.5).
- *Why avoid double compression and restrict IPC codecs (Arrow spec; Wes McKinney [MEMBER], Uwe Korn [maintainer]).* Compressing buffers when transport or storage already compresses worsens performance without meaningful ratio gain (E1.4). In ARROW-300, McKinney limited codecs to fast-decompression options (E1.6) and Korn noted compression forfeits memory mapping (E1.7) and high compression ratios probably only make sense once there is cross-datacenter traffic (E1.8).

**Inferred why.** None needed for the core uncompressed trade; why `snappy` and `zlib` discussed in `#15325` were dropped before PR `#6707` settled on `lz4` and `zstd` is not stated and is inferred as aligning with fast-decompression and ratio coverage (*Inferred*).

**No stated rationale found.** Searching Arrow's `Columnar.rst`, `faq.md` and PR `#6707` returned 0 hits for `time[- ]?series`. No rationale was found in PR `#6707` or `#15325` for choosing the LZ4 frame format over the LZ4 block format.

**Constraints.** In-memory analytical interchange and IPC standard prioritizing SIMD execution, zero-copy shared memory and cross-language interoperability. History: optional per-buffer IPC compression was discussed in ARROW-300 (`#15325`, 2016) and added in PR `#6707` (2020); run-end encoding arrived in format 1.3 (`Columnar.rst`). Guarantees/failure model: O(1) random access (O(log n) for REE) and zero-copy relocation (`Columnar.rst`); crash/storage failure model not stated in the fetched Arrow files.

**Costs and dissent.** Much larger files than Parquet (E1.3), higher mutation cost (`Columnar.rst`), and loss of zero-copy memory mapping whenever buffer compression is turned on (E1.7). *Dissenting comparable:* Apache Parquet (A1.1, E1.1) prioritizes maximum space efficiency with per-column encodings and page codecs at the cost of more expensive decoding into memory.

---

### E2. Lance (`v15.0.0`, Pace et al. arXiv:2504.15247)

Read 2026-12-04 (UTC). Sources: `lance-format/lance` tag `v15.0.0` (`docs/src/format/file/index.md`, `encoding.md`) and Pace et al. (arXiv:2504.15247v1, 2025-04-21).

**What it does.**

- Lance abolishes row groups in favor of independent per-column pages (8 MB recommended) and uses two page layouts: small-value **mini-blocks** (< 32 KiB compressed) and large-value **full-zip** (> 256 bytes).
- For full-zip pages, Lance restricts compression to **"transparent"** encodings (the paper's examples include bit-packing, FSST and dictionary encoding; in the `v15.0.0` `encoding.md` table, full-zip uses `Flat`, `Variable` and `Fsst`, marks `Bitpacking` usable-but-unimplemented, and marks `Dictionary` unused) that allow direct indexing of individual values, forbidding "opaque" cross-value encodings such as delta encoding or multi-value Snappy/Zstd blocks (general codecs may only run per-value). Mini-blocks, by contrast, are decoded as opaque chunks (`encoding.md`: "blocks as opaque chunks. This means we can use any compression algorithm that we deem suitable.").

Source: https://github.com/lance-format/lance/blob/v15.0.0/docs/src/format/file/index.md (E2.1)

> fundamentally harmful to performance. If the row group size is too small then columns will be split into "runt pages" which yield poor read performance on cloud storage. If the row group size is too large then a file writer will need a large amount of RAM since an entire row group must be buffered in memory before it can be written.

Source: https://github.com/lance-format/lance/blob/v15.0.0/docs/src/format/file/encoding.md (E2.2–E2.3)

> As a further consequence, we must ensure that the compression algorithm is "transparent" so that we can index individual values after compression has been applied. This prevents us from using compression algorithms such as delta encoding. If we want to apply general compression we have to apply them on a per-value basis.

> We have to read an entire mini-block to get a single value so we want to keep the mini-block size small.

Source: https://arxiv.org/html/2504.15247v1 (E2.4–E2.6)

> By contrast, opaque encodings do introduce dependencies between data values. Decompression of a single value is impossible, and multiple values must be decompressed to access a single value.

> First, Parquet’s expensive compression may keep the CPU busy, which makes it difficult to keep the disk queue full.

> Lance’s structural encodings can still compress as efficiently as Parquet

**Stated why.**

- *Abolishing row groups (Lance spec).* Row groups force a lose-lose choice between "runt pages" on cloud storage (too small) and high writer RAM buffering (too large) (E2.1).
- *Forbidding delta and multi-value codecs in full-zip (Lance spec & paper).* Full-zip compression must be "transparent" so individual values can be indexed after compression (E2.2); opaque encodings introduce dependencies so that "multiple values must be decompressed to access a single value" (E2.4), which the paper describes as read and compute amplification on the random-access path. The paper also names Parquet's expensive compression as keeping the CPU busy so the disk queue is hard to keep full (E2.5).

**Inferred why.** None needed beyond the authors' explicit statements.

**No stated rationale found.** Lance's `docs/src/format/file/index.md`, `encoding.md` and arXiv:2504.15247v1 have 0 hits for `uuid`; the single hit for `time[- ]?series` (`encoding.md` line 1032) appears only as a bullet ("Time-series data with consistent precision") for decimal-float encoding, with no analysis of time-series table layout.

**Constraints.** Columnar file format designed for multimodal AI/ML workloads (large blobs, embeddings, images, text) requiring fast single-row random access alongside analytical scans. History: Lance v2 (`encoding.md`) replaced row groups with independent column pages and full-zip/mini-block layouts; generic block compression (including Delta) is deferred to unstable format 2.3. Guarantees/failure model: not stated in the fetched Lance format docs and paper.

**Costs and dissent.** Lance claims parity with Parquet compression ratios on its benchmark suite (TPC-H dates, reviews, source code, images, embeddings, HTML; authors' claim, E2.6), so it restricts the encoding menu *while claiming not to give up ratio*; however, the transparency requirement forbids delta in full-zip pages (E2.2), and the `v15.0.0` compression table in `encoding.md` also marks delta unused in the mini-block context even though the same document states mini-blocks are decoded as opaque chunks that may use "any compression algorithm that we deem suitable" (`encoding.md`: "Generic block compression (including Range, Delta, block dictionary compositions and generic mini-block offsets) belongs to the **unstable Lance 2.3** file format"), so the standard monotonic-column encoding is absent from the stable layouts. The paper reports that tuning *Parquet* for high random-access speed trades minor scan performance and RAM, and claims Lance's structural encoding avoids those trade-offs (authors' claim, arXiv:2504.15247v1 abstract). *Dissenting comparable:* Apache Parquet (A1.23) chooses large multi-column row groups (512 MB–1 GB in the spec) specifically for larger sequential I/O and HDFS block alignment.

---

### E3. BtrBlocks (Kuschewski et al., SIGMOD 2023)

Read 2026-12-04 (UTC). Source: Kuschewski, Sauerwein, Alhomssi & Leis, "BtrBlocks: Efficient Columnar Compression for Data Lakes", Proc. ACM Manag. Data 1(2), Article 118, June 2023.

**What it does.**

- Divides each column into 64,000-entry blocks, selects among lightweight schemes (`One Value`, `RLE`, `Dictionary`, `Frequency`, `FOR` + bit-packing, `FastPFOR`, `FastBP128`, `FSST`, `Roaring` bitmaps for NULLs, `Pseudodecimal`) by sampling 10 runs of 64 values (1% of each block), and **cascades** lightweight encodings recursively up to depth 3 (e.g. compressing an RLE run-length array with `One Value`), deliberately **omitting** any general-purpose codec layer (`Zstd`, `Snappy`, `LZ4`).

Source: https://www.cs.cit.tum.de/fileadmin/w00cfj/dis/papers/btrblocks.pdf (in quote order: E3.1, E3.2, E3.3, E3.4, E3.5, E3.6)

> on top of simple encodings are quite inefficient to decompress and thus refrain from using them.

> a chunk size of 64,000 values, we use 10 runs of 64 values each, resulting in a sample size of 1% of the data.

> specialization for columns with only one unique value per block.

> Due to their negligible sizes, we also exclude the datasets IUBLibrary, IGlocations and Hatred1 as well as the date and timestamp columns (which can be represented as integers).

> It excludes RLE, for example, if the average run length is < 2 and Frequency Encoding if ≥50% of values are unique.

> Simple, static heuristics as used by Parquet – such as always encoding strings with dictionaries and always bit-packing integers – are not capable of exploiting the full compression potential of a particular dataset.

**Stated why.**

- *Rejecting general-purpose codecs on top of encodings (BtrBlocks authors).* Measured general-purpose layers (Zstd/Snappy over encodings) as inefficient to decompress, which dominates modern cloud-storage / fast-SSD analytical query cost; cascaded lightweight encodings aim to keep Parquet-level size while decompressing much faster (authors' claim on five largest Public BI Benchmark datasets: scans 2.2× faster and 1.8× cheaper than Parquet, E3.1).
- *Sampled per-block selection (BtrBlocks authors).* Exhaustive trial is slow and Parquet's static heuristics miss dataset patterns (E3.6); sampling 1% via 10 runs of 64 values detects RLE runs while costing 1.2% of total compression time (authors' claim, E3.2).

**Inferred why.** None needed beyond the authors' explicit statements.

**No stated rationale found.** BtrBlocks implements no delta or delta-of-delta encoding, excluded date and timestamp columns from its adapted Public BI Benchmark subset (E3.4; the paper also runs TPC-H), and has 0 hits for `uuid` (its two `time[- ]?series` hits are bibliography citations to Chimp and Gorilla).

**Constraints.** Research/data-lake columnar format evaluated on Public BI business-intelligence tables on fast cloud storage/NVMe where decompression speed dominates scan cost. History: designed in response to Parquet/ORC decompression bottlenecks on fast cloud storage (`btrblocks.pdf` §1–2). Guarantees/failure model: not stated in the fetched BtrBlocks paper.

**Costs and dissent.** On the authors' Public BI benchmark, BtrBlocks trails Parquet+Zstd slightly on pure compressed file size while outperforming the other tested formats, trading that last margin of size for decompression speed. *Dissenting comparable:* ClickHouse (B1.2, B1.3) layers general-purpose `ZSTD` by default, stating that codec CPU is usually outweighed by reduced I/O and that specialized codecs rarely add further improvement once `ZSTD` is present.

---

### E4. Vortex (`0.96.0`)

Read 2026-12-04 (UTC). Sources: `vortex-data/vortex` tag `0.96.0` (`docs/concepts/file-format.md`, `README.md`).

**What it does.**

- Ships an extensible columnar format with two explicit compression strategies: a **default** cascading lightweight strategy tuned for analytical read speed, and a **Compact** strategy using `ZStd` for binary data and `PCodec` for numeric data.

Source: https://github.com/vortex-data/vortex/blob/0.96.0/docs/concepts/file-format.md (E4.1–E4.2)

> The Vortex implementation is tuned to achieve a good balance of compression ratio and read performance for analytical data. For other workloads, different compression strategies may be more appropriate.

> The Compact compression strategy is a strategy that aims to minimize the size of data on disk at the expense of read performance. It uses more aggressive compression techniques that may require more CPU time to decompress.

**Stated why.** Explicitly frames the default vs `Compact` split as a workload-dependent trade-off between read CPU performance and minimum disk size (E4.1, E4.2).

**Inferred why.** None needed beyond the authors' explicit statement.

**No stated rationale found.** Searching Vortex's `docs/concepts/file-format.md` and `README.md` returned 0 hits for `time[- ]?series` and 0 hits for `uuid`; the docs give no dataset details behind `README.md`'s headline claim ("Similar compression ratios" and "100x faster random access reads (vs. modern Apache Parquet)", vendor claim only).

**Constraints.** Extensible columnar file format targeting analytical scans and random-access reads. History and guarantees/failure model: not stated in the fetched `docs/concepts/file-format.md` and `README.md`.

**Costs and dissent.** Explicitly accepts higher decompression CPU in `Compact` mode for smaller files, and larger files in default mode for faster reads (E4.1, E4.2). *Dissenting comparable:* BtrBlocks (E3.1) rejects general-purpose codecs such as Zstd on top of lightweight encodings altogether because its authors found them too slow to decompress.

---

## Cross-cutting encoding matrix

Each row points back to labelled primary quotations in Groups A–E above; no encoding is treated as a standalone comparable.

| Encoding / layer | Stated target data pattern | Stated failure mode or limit | Primary citations |
| --- | --- | --- | --- |
| **Constant / One Value** | Column segment or block where every value is identical (DuckDB's 2022 post names `NULL`-filled columns and rarely changing values such as a sensor `year` column, A2.41) | Applies only when a whole segment/block holds a single value | DuckDB A2.11, A2.41; BtrBlocks E3.3; Parquet zero-bit delta A1.7; Tempo RLE on all-zero D6.3 |
| **RLE / Run-End Encoding (REE)** | Sorted or partitioned columns with consecutive identical values; NULL-heavy columns | Ineffective when average run length is tiny (BtrBlocks excludes RLE below mean run length 2, E3.5); plain RLE loses O(1) random access (Arrow REE uses O(log n) binary search) | DuckDB A2.12; ClickHouse B1.5; C-Store/Vertica B3.4, B3.8; Arrow E1.5; BtrBlocks E3.5 |
| **Dictionary** | Low-cardinality repeating strings or values (exact repeats) | Fails when distinct count or dictionary byte size grows large (fallback to plain/direct/zstd); needs exact repeats, not similar strings; chunk-level dictionaries may be less effective (A2.18) | Parquet A1.5, A1.13; ORC A3.5; DuckDB A2.17; FSST A2.18; ClickHouse B1.15; TimescaleDB B2.6; Tempo D6.2, D6.5 |
| **FSST & `DICT_FSST`** | Short strings (< 200 B, A2.39) that are unique overall but share internal substrings (URLs, emails), or mixed blocks (`DICT_FSST`) | 25% worse than LZ4 on binaries and 2–2.5× worse on large JSON/XML on the Silesia corpus (authors' claim, A2.21); prefix compression fails on UUIDs lacking shared prefixes (A2.20) | DuckDB A2.14, A2.17; FSST A2.18–A2.21, A2.39 |
| **Delta & Delta-of-Delta** | Monotonically increasing/decreasing integers (Delta) or fixed-interval timestamps with small jitter (Delta-of-Delta) | Opaque cross-value dependency prevents direct single-value indexing (Lemire-Boytsov, Lance); unusable on raw IEEE 754 floats due to rounding; jitter or irregular intervals widen deltas | Parquet A1.6, A1.7; Lemire-Boytsov A1.14–A1.15; ORC A3.2; ClickHouse B1.3, B1.10; TimescaleDB B2.5, B2.8; Gorilla/Prometheus D1.1, D1.5, D1.6; Lance E2.2, E2.4 |
| **FOR / PFOR / Bit-Packing** | Clustered integers or Unix timestamps whose absolute values are large but span a narrow local range | Plain FOR is vulnerable to a single outlier widening bit width across the block; PFOR/Patched Base store infrequent outliers (e.g. 5% in ORC, A3.3; 0–30% relevant range in PFOR, A2.38) as exceptions | DuckDB A2.3, A2.13; PFOR A2.16, A2.38; ORC A3.3; ClickHouse `T64` B1.13 |
| **XOR (Gorilla / Chimp / Patas)** | Slowly changing or frequently repeating 64-bit floats in time series | Trailing-zero runs < 6 bits make Gorilla's 6-bit count expand size (Chimp); per-value branching slows decompression (ALP authors claim 55× faster than Gorilla on their 30 datasets); can increase storage on unsuitable floats (ClickHouse) | Gorilla D1.3; Chimp A2.22; Patas A2.23; ALP A2.27; ClickHouse B1.22; TimescaleDB B2.5 |
| **ALP / ALPrd** | Decimal-origin floats/doubles (28 of 30 benchmark datasets per ALP authors); `ALPrd` splits front/back bits for true high-precision doubles | `ALPrd` reaches at most ≈1.2× (authors' claim on their 30 datasets, A2.36); the authors suggest dictionary or RLE before ALP when values repeat (A2.37); Preview status in Parquet `2.14.0` (reader compatibility risk) | ALP A2.24–A2.27, A2.36–A2.37, A2.40; DuckDB A2.28; Parquet A1 (`Encodings.md`) |
| **Byte Stream Split** | Floats, integers or fixed-width arrays fed into a subsequent general-purpose codec | Does not reduce size on its own; only helps when a codec follows | Parquet A1.10, A1.22; DuckDB A2.33 |
| **General-purpose codecs (Zstd, LZ4, Snappy)** | Generic byte-stream redundancy, long strings (> 4,096 chars in DuckDB), or layered over columnar pages/chunks | General-purpose codecs lose ratio on small inputs (C1.3; DuckDB's unnamed-dataset 256 kB claim, A2.7; Snappy matches within 32 KiB blocks, C3.2; LZ4 offsets stop at 64 KiB, C2.6); forces whole-block/page decompression on point reads; higher CPU on write/read (`Zstd` vs `LZ4`/`Snappy`); double compression across layers hurts performance without ratio gain | Zstd C1.1–C1.7; LZ4 C2.1–C2.6; Snappy C3.1–C3.3; DuckDB A2.5–A2.8; ClickHouse B1.3, B1.4, B1.14; Arrow E1.4; BtrBlocks E3.1 |

---

## The fields this client adds (specification properties and encoding-author statements)

No format or engine author writes about this client's specific schema. Each field below is recorded in two quoted parts here: **(1)** what `docs/specs/transect-client.allium` states about the field, and **(2)** what format, engine or encoding authors state about columns carrying that property. The third part—applying those properties to this client (*Inferred*, informs only)—follows under "Application to the fields this client adds (Inferred; informs only)". Both the five fields named in the ticket's "What to investigate" (`run.id`, `position`, `observed_time`, `attribution`, `tenant`) and the two per-row table identifiers exposed by `surface HandOver` (`namespace`, `name`) are covered here.

### 1. Run id (`run.id`, UUIDv7)

- **Specification property.** `Run.id` is a UUIDv7 (`docs/specs/transect-client.allium`, line 229). `surface HandOver` exposes it with `run.last_position` outside the per-row loop (lines 1311–1312). Open question 25 (line 1509) records that, until decided, "a hand-over carries only the run id and last_position once per run"; whether to add the stored position is what remains open.

  Source: `docs/specs/transect-client.allium` (lines 227-229)

  > entity Run {
  >     confluence: Confluence
  >     id: String                      -- a UUIDv7

- **What authors state about UUIDv7 and constant values.**
  - RFC 9562 (§5.7, cited earlier in `research/12`, C2) defines UUIDv7 as a 48-bit big-endian Unix-epoch millisecond timestamp followed by version/variant bits and 74 random (or counter/sub-ms) bits:

    Source: https://www.rfc-editor.org/rfc/rfc9562.txt (F1.1)

    > milliseconds in the most significant 48 bits and filling the remaining 74 bits, excluding the required version and variant bits, with random bits for each new UUIDv7 generated to provide uniqueness

  - On **single-value segments**, DuckDB's authors state that Constant encoding stores one value for the whole segment (A2.11), Parquet's `DELTA_BINARY_PACKED` collapses identical blocks to zero bit width (A1.7), and BtrBlocks uses `One Value` for single-unique-value blocks (E3.3).
  - On **multi-value UUID columns**, TimescaleDB's `UUID Compressor` (`2.32.2`) delta-of-delta encodes the leading timestamp half, stores the second 64-bit half uncompressed, and recompresses with a dictionary only when batch cardinality is low (B2.8). ClickHouse treats UUIDs as 16 random bytes (B1.17), warns that putting a UUID before lower-cardinality columns in a primary key hurts other columns' compression (B1.7), and stores incompressible hash blocks raw in adaptive mode (B1.13). Tempo notes that high-cardinality or long strings such as UUIDs can use `zstd` instead of dictionary encoding (D6.5). FSST's authors state that UUIDs lack long shared prefixes for prefix compression (A2.20). Neither DuckDB's docs, Parquet's spec, ORC's spec, nor ClickHouse's `uuid.mdx` states how a multi-value random or v7 UUID column compresses under generic codecs.

### 2. Position (`row.position`)

- **Specification property.** Every accepted row receives `run.last_position + 1` from a single monotonically increasing integer counter owned by `Run` (lines 233, 705, 714); `PositionsOnlyIncrease` (lines 1341-1345) confirms positions only increase within the run, with gaps possible when rows are lost or superseded, and `StoreSupersededKeyedRow` (lines 825-827) notes storage order may differ from position order.

  Source: `docs/specs/transect-client.allium` (lines 1341-1345)

  >     @guarantee PositionsOnlyIncrease
  >         -- Positions come from a counter that only increases within the
  >         -- run. last_position is the highest assigned, so a gap at the end
  >         -- is as visible as one in the middle. Whether a collector can tell
  >         -- such a gap from rows still waiting is open question 25.

- **What authors state about monotonically increasing integer sequences.** Lemire & Boytsov state that sorted integers yield small non-negative deltas that compress more efficiently (A1.14); ORC RLE v2 selects `Delta` for monotonically increasing sequences (A3.2); Parquet `DELTA_BINARY_PACKED` adapts bit width per miniblock (A1.6, A1.7); DuckDB's `bitpacking.cpp` checks whether delta needs fewer bits than plain FOR per 1,024 values (A2.3); ClickHouse names `Delta` and `DoubleDelta` for monotonic sequences with small or constant strides and notes `T64` won on steadily growing integers in its adaptive example (B1.3, B1.10, B1.13); OTel Arrow uses explicit delta encodings on `id` columns to create long runs of small integers (D2.10). Conversely, C-Store (B3.1, B3.2) and Vertica (B3.7) distinguish self-ordered from foreign-ordered columns, and PFOR (A2.16) notes that outliers/large gaps widen plain FOR bit widths unless patched.

### 3. Observed time (`row.observed_time`)

- **Specification property.** Set to `now` at `AcceptRow` (line 705): UTC wall clock in microseconds since the Unix epoch; within one process it never moves backwards and may repeat the previous reading (`ClockNeverMovesBackwards`, lines 1248-1254, quoted above in "What the repository says today").

  Source: `docs/specs/transect-client.allium` (line 337)

  >     observed_time: Timestamp        -- the client's clock when the row was accepted; for a keyed value, when its latest write was accepted

- **What authors state about timestamp columns.** DuckDB's Raasveldt states that Frame of Reference is "very powerful when storing dates and timestamps" because Unix microsecond/day values have large absolute numbers while values within a segment stay close together (A2.13), and DuckDB's indexing guide claims an ordered `DATETIME` column was 2.5× smaller than an unordered one on LDBC SF300 (A2.29). Gorilla observes most ODS points arrive at a fixed interval (D1.1, D1.2) and states that while it "does work more efficiently if data are timestamped at regular intervals, it can handle arbitrary and changing intervals" (D1.18); TimescaleDB applies delta-of-delta to regular-interval time columns (B2.13); ClickHouse states `DoubleDelta` is optimal for constant-stride sequences (B1.10); and Prometheus had to widen Gorilla's second-resolution buckets when moving to milliseconds (D1.6). ORC splits timestamps into seconds and trailing-zero-trimmed nanoseconds (A3.6). On a customer meter-data dataset of 200M rows (authors' claim), Vertica compressed the regular-interval timestamp column to 20 MB (B3.10).

### 4. Attribution (`row.attribution`)

- **Specification property.** A three-value enum (`attributed | unattributed | untenanted`, line 134). By `TenantFreeTablesStoreNoTenant` (lines 1077-1081), every row of a tenant-free table carries `untenanted`, while rows of a tenant-scoped table carry only `attributed` or `unattributed`.

  Source: `docs/specs/transect-client.allium` (lines 131-134)

  > -- How a row is marked for tenancy. attributed: it carries the tenant that
  > -- was bound. unattributed: its table is tenant-scoped and no tenant was
  > -- bound. untenanted: its table is tenant-free.
  > enum Attribution { attributed | unattributed | untenanted }

- **What authors state about single-value and low-cardinality columns.** Single-value segments collapse to a single value under DuckDB Constant encoding (A2.11), BtrBlocks `One Value` (E3.3), and Parquet zero-bit-width blocks (A1.7). Low-cardinality columns are the stated target of dictionary encoding (Parquet A1.5, ClickHouse `LowCardinality` `< 10,000` B1.15) and RLE when sorted or clustered (DuckDB A2.12, ClickHouse B1.5, C-Store Type 1 / Type 2 B3.1, B3.4).

### 5. Tenant (`row.tenant`)

- **Specification property.** An optional opaque string (`tenant: String?`, line 216, open question 2). By `OnlyAttributedRowsCarryATenant` (lines 1071-1075), `tenant` is `null` whenever `attribution != attributed` (including every row of every tenant-free table and every unattributed row of a tenant-scoped table).

  Source: `docs/specs/transect-client.allium` (lines 1071-1075)

  > invariant OnlyAttributedRowsCarryATenant {
  >     for row in Rows:
  >         (row.attribution = attributed implies row.tenant != null)
  >         and (row.attribution != attributed implies row.tenant = null)
  > }

- **What authors state about nullable, opaque string columns of varying cardinality.**
  - *All-NULL or sparse-NULL columns:* Parquet encodes NULLs only in RLE definition levels with zero data payload (A1.2); ORC omits the `PRESENT` stream when non-null and writes Boolean RLE otherwise (A3.4); DuckDB's 2022 post names Constant for `NULL`-filled columns and RLE for columns with many `NULL`s (A2.41, A2.12), while `v2.0.1` lists `Roaring` for validity masks; OTAP omits all-null optional columns (D2.11); ClickHouse warns `Nullable` adds a separate mask file and usually hurts performance (B1.16).
  - *Cardinality and sort interaction:* Dictionary encoding helps when distinct values are few relative to rows per group or part (Parquet A1.5, ClickHouse `< 10,000` vs `> 100,000` B1.15, TimescaleDB B2.6), and falls back or hurts when cardinality is high. Sorting/grouping by a low-cardinality column lengthens runs (Abadi B3.4, ClickHouse B1.5–B1.6), whereas high-cardinality grouping starves batch sizes (TimescaleDB B2.4, Loki D3.4–D3.5). Unique strings with internal repetition suit FSST/`DICT_FSST` (A2.14, A2.17); FSST's authors state UUIDs lack long shared prefixes (A2.20), and Tempo notes high-cardinality or long strings such as UUIDs can use `zstd` instead of dictionary encoding (D6.5).

### 6. Table `namespace` and `name` (exposed per offered row on `surface HandOver`)

- **Specification property.** `surface HandOver` (lines 1321-1323, quoted in "What the repository says today") exposes `row.counters.table.definition.namespace` and `row.counters.table.definition.name` beside every offered row, in addition to listing each table's `TableDefinition` once in `run.counters`. Open question 9 leaves `namespace` as a name only; open question 10 notes every table has a `namespace` and `name`.
- **What authors state about constant or low-cardinality string identifiers.** DuckDB stores one value for a segment whose values are all identical (A2.11), and BtrBlocks has `One Value` for single-unique-value blocks (E3.3). Dictionary encoding targets repeated values and falls back when the dictionary grows too big (A1.5; ClickHouse `LowCardinality` `< 10,000`, B1.15). RLE suits repeats when data is sorted or partitioned (A2.12). Tempo's authors state that their nested schema shrank blocks by not duplicating resource-level attributes such as `service.name` on every span (D6.1).

---

## How at-rest columnar formats differ

Comparing what each at-rest format decides for the writer, what it leaves to the writer, and what its authors state about time series. No format is selected or recommended; DuckDB is cited as a leaning (`CONTEXT.md`).

| Dimension | Apache Parquet (A1) | DuckDB native *(leaning)* (A2) | Apache ORC (A3) | Lance (E2) | BtrBlocks (E3) | Vortex (E4) |
| --- | --- | --- | --- | --- | --- | --- |
| **Container unit** | Row groups (spec 512 MB–1 GB; Java default 128 MB) & pages (spec 8 KB; Java 1 MB) | Row groups of 122,880 rows in fixed 256 KiB blocks | Stripes (spec ~200 MB; Java default 64 MiB), 10k-row index strides, 256 KiB codec chunks | No row groups; independent 8 MB per-column pages, < 32 KiB mini-blocks or full-zip | 64,000-entry independent column blocks | Extensible columnar segments with pluggable strategies |
| **What the format decides** | Wire grammar of encodings, codecs, Dremel levels, optional `sorting_columns` | Engine-internal automatic two-pass `final_analyze` per column segment at checkpoint (tied to storage version) | Typed streams (`PRESENT`/`DATA`/`LENGTH`/`SECONDARY`), RLE v2 4-mode run grammar, chunk headers | Transparent-only constraint for full-zip (> 256 B); forbids cross-value delta/block codecs there | Sampled 1% per-block scheme selection + depth-3 lightweight cascading; no general codec | Two named strategies (default analytical vs `Compact` using Zstd + PCodec) |
| **What is left to the writer** | Per-column codec, encoding selection (v1 vs v2 defaults differ sharply across engines), row-group/page/dictionary sizes, sort order | Row insertion order (or explicit sort), `force_compression` override, `zstd_min_string_length`, `ROW_GROUP_SIZE` | Codec choice, stripe/chunk size, `orc.dictionary.key.threshold` (0.8), `SPEED` vs `COMPRESSION` strategy | Page size, mini-block vs full-zip cutoff, choice among allowed transparent encodings | Block size parameter, recursion depth | Choice between default and `Compact` strategy |
| **General-purpose codec layer** | Optional per page (8 codecs; Snappy common default in Java/DuckDB, Zstd in Iceberg) | None for numeric/short strings; Zstd only for strings > 4,096 chars by default (since 1.2.0) | Optional per 256 KiB stream chunk (incompressible chunks stored raw) | Per-value only in full-zip; disallowed as opaque multi-value block codec there | Omitted deliberately for decompression speed | Absent in default strategy; Zstd in `Compact` |
| **What authors state about time series** | 0 hits for `time[- ]?series` across 8 fetched spec files; 1 user issue (#401) for Gorilla; ALP added in Preview | ALP's authors (A2.40) evaluate 13 time-series datasets; DuckDB's own docs have 1 passing hit (Vergesort sorting post) and FOR cites Unix timestamps, with no time-series storage guide | 0 hits across 3 fetched spec/config files; Timestamp splits seconds + trimmed nanoseconds without mentioning time series | 1 bullet naming "Time-series data with consistent precision" under decimal-float encoding; no time-series layout discussion | Excluded date and timestamp columns from its adapted Public BI Benchmark subset (E3.4; also runs TPC-H); no delta/DoD scheme; hits only in bibliography | 0 hits across fetched format doc and README |

---

## Where compression is decided across comparable pipelines

Comparable telemetry and analytical pipelines split compression, batching, sorting and recompression across three stages. This table reports how each comparable divides those choices and its stated why; it does not prescribe placement for this client.

| Comparable | Producing client / SDK | Intermediate collector / broker | Final store / compactor | Stated rationale for the split |
| --- | --- | --- | --- | --- |
| **Prometheus (D1)** | Raw exposition (HTTP handler compresses only if scraper requests); Remote Write 2.0 sender interns strings + mandatory block Snappy | N/A (or remote-write proxy/Mimir receiver) | TSDB head encodes 120-sample XOR/DoD chunks at append; optional WAL Snappy; background block compaction (2h → larger) | Snappy kept mandatory over `zstd`/`s2`, citing receiver CPU and memory in preliminary tests the authors say they must repeat and PRW 1.0 compatibility (D1.11–D1.12, D1.19); stateless per-request interning avoids stream stickiness (D1.13); 120-sample chunks hit Gorilla's ratio curve (D1.8); append-time encoding *Inferred* (D1); WAL and Remote Write 1.0 Snappy: no stated rationale found |
| **OpenTelemetry & OTel Arrow (D2)** | OTLP client chooses `none`/`gzip` (SIG default); SDK batches (512 spans) with no stated compression tie | Collector `batchprocessor` batches (8,192) to compress better; Phase 1 OTel Arrow converts to sorted, Zstd-compressed Arrow IPC at edge collector | Backend store (outside OTel) | SIGs choose the default codec for technical constraints such as mobile senders (D2.2); row OTLP suits < 50 entries while edge collector aggregates large batches to cut WAN egress cost (D2.5, D2.6); `gzip` as sole codec and client-side choice: no stated rationale found (D2); edge rather than SDK conversion *Inferred* |
| **Grafana Loki (D3)** | Push API sends Snappy-compressed Protobuf (or gzip JSON) | N/A (distributors route to ingesters) | Ingester holds uncompressed head block, compresses 256 KiB cut blocks (`gzip`/`snappy`/`lz4`), flushes 1.5 MiB chunks; no chunk-rewriting compactor documented | Compressing cut blocks in RAM cuts memory TCO vs holding uncompressed order-agnostic chunks (D3.7, D3.8); `snappy` avoids `gzip` read slowdowns (D3.2, D3.11); push-API Snappy: no stated rationale found; uncompressed head *Inferred* (D3.10) |
| **Apache Kafka (D4)** | Producer batches (`batch.size`, `linger.ms`) and compresses full batches (`none`/gzip/snappy/lz4/zstd + level) | Broker decompresses to validate, stores producer's compressed bytes verbatim unless topic codec differs (no recompress on level mismatch) | Consumer decompresses | Cross-message redundancy needs batching (D4.1); one shared compressed batch format avoids byte copying (D4.7); no stated rationale found for skipping recompression on level mismatch (D4.6) |
| **ClickHouse (B1)** | Client chooses wire codec (`LZ4` default, `ZSTD` for egress) and optional pre-sorting / 20k-row batching (B1.24) | Optional server-side async insert buffer shifts batching off clients (B1.21) | Server decompresses wire payload, sorts by key, writes compressed part (`LZ4` for < 100 MiB parts on master), background merges decompress + recompress (`ZSTD(3)` / TTL `RECOMPRESS` B1.25 / adaptive codecs) | Wire codec optimizes network vs CPU (B1.20); small parts compress poorly and overload merges (B1.19); adaptive codec selection runs on background merges so insert speed is unaffected (B1.12); writing small parts with `LZ4` and recompressing to `ZSTD(3)` on merge has no stated why (*Inferred*, B1.14) |
| **TimescaleDB (B2)** | Standard SQL inserts (uncompressed rowstore) | None | Background compression policy converts older chunks into 1,000-row columnar batches sorted by `segmentby`/`orderby` | Keeps recent data uncompressed for high ingest rate and fast recent point queries (B2.12); compresses colder chunks asynchronously |
| **Apache Iceberg (D5)** | Streaming writers may skip default sort order | Table properties set Parquet codec (`zstd`), row-group size (128 MB) | Offline maintenance (`rewriteDataFiles`) bin-packs, sorts or Z-orders small files into 512 MB targets | Sorting at streaming ingest can be prohibitively expensive (D5.1); maintenance eliminates manifest bloat and file-open overhead (D5.3); `zstd` and 128 MB defaults, and sort/Z-order for ratio: no stated rationale found (D5) |
| **Grafana Tempo (D6)** | Clients send traces (OTLP/Jaeger/etc.) | None | Ingester writes Parquet directly (`LZ4`, dict, delta, RLE, `zstd` blobs); compactor merges like-encoded Parquet blocks | Proposal prefers ingester-written Parquet over compactor-side proto conversion without stating why (D6.4); compactor merges only like-encoded blocks (constraint, D6.6; no stated why) |
| **DuckDB *(leaning)* (A2)** | Embedded single-writer library: no separate tiers (A2 Constraints) | None | Same process: appends go to memory/WAL; at checkpoint (default 16 MiB WAL) it analyses and compresses 122,880-row groups into 256 KiB blocks | No stated rationale found for deferring compression to checkpoint (A2); the two passes over a segment are cheap because a segment fits in CPU caches (A2.10) |

---

## What compression costs

Primary-source statements of compression costs, grouped by cost axis. (Which of these costs would fall inside this client's host process is analyzed under "Which compression costs would fall inside the host's process".)

- **Write-side CPU:** Higher `ZSTD` levels increase write time with diminishing returns above level 3 (`parquet-java` A1.20; ClickHouse B1.4, and ClickHouse `codec.mdx` `97c030682c` unquoted summary in B1 reporting `ZSTD(1)` 1.5–1.7× slower than `LZ4` on ClickBench `hits`, authors' claim); Kafka KIP-390 frames compression level directly as CPU vs I/O (D4.5); DuckDB pays two-pass segment analysis CPU at checkpoint (A2.10); Capacitor pays bounded row-reordering CPU at load (B4.4); Prometheus Remote Write 2.0 reports preliminary tests, still to be repeated, in which stronger wire codecs raised receiver-side CPU and memory (D1.11, D1.12).
- **Write-side memory and buffering:** Larger row groups, stripes and compression chunks require more RAM buffered before flush (Parquet A1.3, A1.18; DuckDB A2.31; ORC A3.8; Lance E2.1); Kafka producers allocate batch buffers plus extra compression memory (D4.4); OpenTelemetry Collector batching per tenant/metadata key multiplies pending-batch RAM (D2.4); TimescaleDB backlogs risk OOM during bulk chunk compression (`columnstore-backlog-ooms.md`); OTel Arrow reports adaptive schemas save RAM over wide static schemas (D2.14).
- **End-to-end latency and queryability delay:** Accumulating larger batches to improve compression adds pipeline latency (Kafka `linger.ms`, D4; OTel Arrow 2024 post, D2.12; ClickHouse async inserts delay queryability until flush, B1.23).
- **Read-side CPU, point-read amplification and loss of memory mapping:** Block-based general-purpose codecs force decompressing whole blocks/pages (Raasveldt states general-purpose codecs need blocks of at least 256 kB for a good ratio, on a dataset the post does not name, A2.7) even for a single-row lookup (DuckDB A2.8; Lance E2.3–E2.5); Abadi et al. also found Huffman and Arithmetic encoding prohibitively expensive to decompress inside a database (B3.5); `gzip` slows Loki queries under load (D3.2); BtrBlocks measured general-purpose codecs over encodings as inefficient to decompress (E3.1); Arrow loses zero-copy memory mapping whenever buffer compression is enabled (E1.7); Gorilla's bit-level branching slows float decompression compared to byte-aligned Patas or vectorized ALP (A2.23, A2.42, A2.43, A2.44, A2.27); delta coding requires prefix-summing for random access (Lemire-Boytsov A1.15).
- **Compaction, merge and recompression amplification:** ClickHouse merges decompress input parts, merge sorted columns and recompress every merged part (B1); Prometheus's compacted output briefly coexists with its input blocks on disk, temporarily exceeding retention size (D1); TimescaleDB chunk merges decompress first and DML on compressed tuples can revert mini-batches to rowstore (B2); Tempo compacts a block only with others sharing its compaction window, data encoding, format version and dedicated column configuration, so a configuration change splits blocks into separate compaction groups (D6.6); Kafka brokers decompress every compressed batch to validate it even when storing the compressed bytes verbatim (D4.2).
- **Interoperability and reader compatibility:** Newer encodings (`DELTA_BINARY_PACKED`, `BYTE_STREAM_SPLIT`, `ALP`) cannot be written by default in interchangeable Parquet files until downstream readers adopt them (DuckDB A2.32; Parquet `ALP` Preview A1); Parquet deprecated its original `LZ4` codec because undocumented framing broke cross-implementation reads (A1).

---

## Comparables that chose otherwise

Systems whose authors explicitly gave up compression ratio—or rejected standard columnar compression practices—for another end, with their stated why:

1. **Giving up compression for zero-decode CPU access — Apache Arrow (E1).** Explicitly sacrifices Parquet-level space efficiency so buffers sit in CPU-native layout for O(1) random access and zero-copy memory mapping (E1.1–E1.3, E1.7), warning against double compression when transport or storage already compresses (E1.4).
2. **Giving up compression ratio for speed — Snappy (C3) and LZ4 (C2).** Both omit entropy coding by design (C2.5, C3); Snappy explicitly accepts 20%–100% larger files than `zlib` fastest mode for an order-of-magnitude speedup (C3.1), and LZ4 exposes an acceleration knob trading ratio for speed (C2.1). Prometheus Remote Write 2.0 (D1.11–D1.12) keeps Snappy mandatory, citing preliminary receiver CPU and memory tests and PRW 1.0 compatibility (D1.19); Loki, whose default `chunk_encoding` is `gzip` (D3.2), recommends `snappy` over it for speed (D3.11) and calls `LZ4` a compromise of speed and ratio (D3.12).
3. **Giving up row groups and opaque encodings for random access — Lance (E2).** Abolishes row groups to avoid the runt-page vs writer-RAM trap (E2.1) and forbids delta encoding and multi-value block codecs in full-zip pages because cross-value dependencies prevent indexing or decoding a single value without decompressing others (E2.2, E2.4), while claiming ratio parity on its multimodal benchmark suite (E2.6).
4. **Rejecting general-purpose codec layering on top of lightweight encodings — BtrBlocks (E3) and DuckDB *(leaning)* (A2).** Both reject general-purpose codecs over lightweight encodings for decompression CPU and small-block point-read costs (E3.1, A2.6–A2.8), though DuckDB later added `ZSTD` specifically for strings longer than 4,096 characters (A2.5) and ClickHouse dissents in the opposite direction by recommending `ZSTD(1)` first and noting specialized codecs rarely improve further in its presence (B1.3, B1.22).
5. **Shipping an explicit two-ended trade — Vortex (E4).** Separates a read-speed-oriented default strategy from a `Compact` strategy (`ZStd` + `PCodec`) that trades read CPU for minimum disk size (E4.1–E4.2).
6. **Keeping recent writes uncompressed before columnar compression — TimescaleDB recent chunks (B2.12) and C-Store WS (B3.3).** Freedman states the why (high ingest rates and fast point queries on recent data, B2.12). Stonebraker et al. state that WS is "trivial in size relative to RS" (B3.3). DuckDB *(leaning)* also defers compression to checkpoint (A2) and Loki keeps an uncompressed head block (D3.10), but neither states why (A2 "No stated rationale found"; D3 *Inferred*), and Loki is a stream-oriented log store rather than columnar storage.

---

## Candidates not examined, or dropped

- **Meta Nimble** (`facebookincubator/nimble` commit `acead744`): inspected during Survey F; dropped as a comparable because its `README.md`, `COMPRESSION.md` and `ENCODING_SELECTION_FLOW.md` state no trade-off giving up compression for another end (beyond skipping streams smaller than 25–64 bytes or failing a 0.98 accept ratio) and carry no stability guarantee.
- **InfluxDB 3 / IOx** (Parquet-at-ingest with compactor sorting/deduplication): not opened; Grafana Tempo (D6) fills the Parquet-at-ingest comparable slot with primary design proposals.
- **VictoriaMetrics**, **Grafana Mimir**, **Apache Pulsar / Redpanda**, **Elasticsearch / Lucene**: noted during Survey E as related pipelines/stores; not opened to keep the comparable list bounded.
- **FastLanes** (Afroozeh & Boncz, PVLDB 2023) and **ZXC** (third-party codec appearing in ClickHouse master docs): not opened; ALP (A2) already covers the FastLanes authors' floating-point encoding.
- **Third-party benchmarks excluded:** `lzbench` and the Silesia corpus appear only as the tools/corpora cited inside Zstd/LZ4/ClickHouse primary claims; Richard Startin's third-party blog on UUID compressibility was not opened; Fabian Reinartz's 2017 TSDB blog post (`fabxc.org/tsdb`) no longer resolves live and was not quoted from a secondary archive (its 120-sample rationale is cited directly from Reinartz's primary GitHub issue `prometheus-junkyard/tsdb#93`, D1.8).

---

## This client's constraints

Drawn from `docs/specs/transect-client.allium`, `.scratch/client-spec/CONTEXT.md` and `rough_ideas.md`:

- **Host-application safety:** The client never harms the host application (`CONTEXT.md`, line 26): writes never fail and never block (`NeverFailsNeverBlocks`), queues are bounded per table (`TableCounters`, line 292), a failed store drops its batch once with no retry (`FailureCostsOneBatch`, line 1287; ticket 20), and a dead data writer stays stopped for the rest of the run (ticket 20).
- **Data writer placement and single writer:** `transect-client.allium` (lines 1269–1270, 1283–1285) places the single data writer as "the client's own thread" inside the host process (`OneDataWriter`). `rough_ideas.md` (lines 23 and 38) instead places the queue and writer thread "outside the worker processes" on the same application instance. Under either placement, the writer runs on the application host/container rather than on a dedicated storage cluster, and shares the host's CPU, RAM and local disk (ephemeral if the host is a Kubernetes pod, a leaning, `CONTEXT.md`, line 85).
- **Host environment (leaning) and local disk bound:** Ephemeral cloud environments such as Kubernetes worker pods (e.g. GKE) are recorded as a leaning (`CONTEXT.md`, line 85). Local databases are bounded in size (settled in ticket 20; the bound and configuration remain open question 8), and on Kubernetes a full ephemeral volume usually surfaces as pod eviction (`research/17-platform-facts.md`, C5).
- **Counter, batching and clock semantics:** One monotonic counter (`Run.last_position`, `PositionsAreUniqueWithinARun`, lines 1039–1043) assigns positions across every table and tenant in a run. Each table has its own queue, while `TakeBatch` (lines 770–779) sets no batch size bound, no wait promise, no row order and no single-table restriction; `offered_rows` is an unordered set (line 255); `StoreSupersededKeyedRow` notes storage order may differ from position order (lines 825–827). `observed_time` reads the process-local wall clock in UTC microseconds, never moving backwards and permitting repeated readings, with no cross-process ordering promise (`ClockNeverMovesBackwards`, lines 1248–1254).
- **Schema shape:** Seven flat column types (`boolean | integer | float | text | bytes | timestamp | json`, line 116), required or optional, with no nested column type, no integer or floating-point width/precision specified, and `json` as the only semi-structured type.
- **Undecided formats and hand-over transport:** The local databases' on-disk form is private and undecided (`PrivateOnDiskForm`, line 1290; `CONTEXT.md`, line 87); DuckDB is recorded only as a leaning (`CONTEXT.md`, line 87). The client pushes hand-overs to the collector (decided 2026-12-01, ticket 20), while the hand-over's wire/file form is open question 15 (line 1500), and whether transmitted bytes match on-disk files is explicitly TBD (`CONTEXT.md`, line 88).
- **Downstream architecture (excluded from specification):** `rough_ideas.md` describes a cluster collector gathering, compacting and publishing to object storage at a 5-to-15-minute freshness target (lines 5, 23, 43) and a separate object-storage compactor and optional tenant projection service; all of these sit outside `transect-client.allium`'s Excludes boundary (line 40).

---

## Application to the fields this client adds (Inferred; informs only)

Every application below is **Inferred** from the specification properties and encoding-author statements recorded under "The fields this client adds (specification properties and encoding-author statements)" above; because no format or engine author writes about this client's schema, every point below **informs** only and never **justifies**, and any magnitude requires measurement on real data (see "Follow-ups only a measurement could settle").

### 1. Run id (`run.id`, UUIDv7) — *Inferred, informs only*

- **Hand-over header:** Because `surface HandOver` exposes `run.id` once at run scope outside `for row in run.offered_rows` (lines 1311–1312; open question 25), a hand-over need not repeat `run.id` on every row.
- **If materialized as a column (*Inferred*; on-disk form is excluded from the specification):** Within one run, every row carries the same `run.id` (whether local databases a previous run left in the same location are kept is open question 6, line 1495), matching single-value segment encodings (DuckDB Constant A2.11, BtrBlocks `One Value` E3.3) and dictionary encoding (Parquet A1.5); Parquet's zero-bit-width delta block (A1.7) supports only `INT32`/`INT64`, so it would apply to the `String` `run.id` (line 229) only through an integer mapping the specification does not make (*Inferred*). Downstream in a shared store combining many runs, a `run.id` column holds multiple UUIDv7 values: RFC 9562 (F1.1) puts a 48-bit millisecond timestamp in the high bits and 74 random (or counter) bits in the low bits, so if rows from one run remain contiguous, RLE/dictionary still collapses runs per `run.id`; if rows from many distinct runs are interleaved, TimescaleDB's UUIDv7 compressor (B2.8) delta-of-delta encodes only the leading timestamp half while storing the remaining 64 bits uncompressed unless batch cardinality is low, FSST's authors note UUIDs lack shared prefixes for prefix compression (A2.20), Tempo notes UUIDs can use `zstd` rather than dictionary encoding (D6.5), and ClickHouse warns placing a high-cardinality UUID ahead of lower-cardinality columns in a sorting key hurts compression of other columns (B1.7).

### 2. Position (`row.position`) — *Inferred, informs only*

- Because one counter (`Run.last_position`) serves all tables and tenants in a run (`PositionsAreUniqueWithinARun`), positions within any single time-series table are strictly increasing when kept in acceptance order, **but their step size is not a constant 1**: writes accepted for other tables, and this table's accepted rows later lost on a failed store (`lost_store_failed`), introduce variable gaps between consecutive stored rows of one table (while removal of the oldest unconfirmed rows at open question 8's bound trims the front, settled but not modelled by the rules, and `lost_shutdown` discards the queued tail when `establish` ends); a write refused before acceptance takes no position (lines 702–714).
- *Inferred:* If stored in acceptance order per table, variable non-negative gaps match variable-width Delta / `DELTA_BINARY_PACKED` / FOR / PFOR (A1.6, A1.14, A2.3, A3.2) more closely than constant-stride `DoubleDelta` (B1.10), while large write bursts on sibling tables create occasional large-gap outliers that widen plain FOR bit widths unless patched (A2.16, A3.3). If rows are instead sorted by another column (such as `tenant` or an application dimension) or written out of position order (`StoreSupersededKeyedRow`, lines 825–827), `position` becomes a foreign-ordered, all-unique integer column (C-Store Type 4, B3.2), monotonic at most within each group and jumping backwards at every group boundary inside a segment.

### 3. Observed time (`row.observed_time`) — *Inferred, informs only*

- `observed_time` is UTC microseconds since the Unix epoch, non-decreasing within one process and permitted to repeat (`ClockNeverMovesBackwards`, lines 1248–1254). Unlike fixed-interval metric scrapes (60 s in Gorilla D1.1; periodic intervals in TimescaleDB B2.13 and Vertica B3.10), application-driven log and event rows arrive at irregular intervals and bursts.
- *Inferred:* Within an arrival-ordered segment of one run, large absolute microsecond timestamps span a tight local time range, matching DuckDB Frame of Reference's stated timestamp pattern (A2.13) and, being non-decreasing, first-order delta encodings (A1.6, A1.14, A3.2), and burst repeats yield zero deltas. By contrast, the fixed intervals under which delta-of-delta compresses best (Gorilla D1.1–D1.2, TimescaleDB B2.13, ClickHouse `DoubleDelta` B1.10) do not hold for irregular application events—Gorilla still handles arbitrary and changing intervals, only less efficiently (D1.18)— and microsecond precision creates deltas 1,000× larger than Prometheus's milliseconds (which already required widening Gorilla's second-resolution buckets, D1.6). Because `ClockNeverMovesBackwards` promises no ordering across processes, merging rows from multiple instances downstream breaks per-process monotonicity unless re-sorted.

### 4. Attribution (`row.attribution`) — *Inferred, informs only*

- In a tenant-free table, every row carries `untenanted` (`TenantFreeTablesStoreNoTenant`, lines 1077–1081), which is a single-value column matching Constant / `One Value` encoding (A2.11, E3.3), and Parquet's zero-bit-width delta block (A1.7) only if `attribution` were mapped to `INT32`/`INT64` (*Inferred*).
- In a tenant-scoped table, `attribution` takes at most two values (`attributed` and `unattributed`). *Inferred:* Across any batch or row group, two distinct values sit far below ClickHouse's `LowCardinality` guidance of fewer than 10,000 distinct values (B1.15) and need not trip Parquet's size or distinct-count fallback (A1.5), though in a batch of very few non-null rows ORC's 0.8 distinct-to-non-null threshold (`orc.dictionary.key.threshold`, "What it does" under A3) would still turn dictionary encoding off; whether it applies depends on batch size and writer policy, and if unattributed writes are rare, long runs of `attributed` also suit RLE without sorting on `attribution` (A2.12).

### 5. Tenant (`row.tenant`) — *Inferred, informs only*

- In a tenant-free table, `tenant` is `null` on every row (`OnlyAttributedRowsCarryATenant`, lines 1071–1075), matching all-NULL representations with zero data payload (Parquet RLE definition levels A1.2, DuckDB Constant A2.41, OTAP omitted optional columns D2.11) while avoiding ClickHouse's `Nullable` separate-file cost (B1.16) if absent from the table's stored columns.
- In a tenant-scoped table, `tenant` is an opaque string whose cardinality, skew and byte structure are unknown to the client (open question 2). *Inferred:* Under low-to-moderate distinct tenant counts per row group or part, dictionary encoding (A1.5, B1.15, B2.6) applies; under very high tenant cardinality, dictionaries can overflow/fall back (A1.5, B1.15) and grouping or partitioning batches by tenant risks starving batch sizes and lowering compression (TimescaleDB B2.4, Loki D3.4–D3.5) or multiplying pending-batch RAM (OTel Collector D2.4). Whether tenant strings share internal prefixes/substrings or resemble random UUIDs determines whether FSST/`DICT_FSST` (A2.14, A2.17) or `zstd` (D6.5) behaves differently—only measurement on real tenant distributions can establish the crossover.

### 6. Table `namespace` and `name` — *Inferred, informs only*

- `surface HandOver` exposes `namespace` and `name` both once per `TableDefinition` and beside each offered row (lines 1314–1323). *Inferred:* If a local store or hand-over groups rows per table, `namespace` and `name` are constant within each table (Constant / `One Value`, A2.11, E3.3) or represented structurally at the table level rather than repeated per row (comparable to Tempo avoiding flattening resource attributes across spans, D6.1). If rows from multiple tables are interleaved in a single stream or file, `namespace` and `name` behave as low-cardinality strings whose compression depends on dictionary encoding (A1.5, B1.15) and whether rows are grouped by table for RLE locality (A2.12, B1.5).

---

## Specification order compared with orders the sources describe

The specification's ordering guarantees differ in four concrete ways from the sorted inputs that columnar engines describe as compressing well:

1. **Multi-table interleaving vs single-table ordered segments:** `TakeBatch` (lines 770–779) imposes no single-table constraint, no size bound, and no row order across tables, and `offered_rows` is an unordered set (line 255). By contrast, ClickHouse (B1.1), TimescaleDB (B2.1), Vertica (B3.8), DuckDB's indexing guide (A2.29) and OTel Arrow (D2.8) all assume rows are organized per table before sorting or encoding; OTel Arrow explicitly rejected a single mixed/nested structure so each table could be sorted independently (D2.8).
2. **Arrival order vs ascending-cardinality sort order:** Within one table, `TakeBatch` (lines 770–779) sets no row order, so arrival order holds only *if* an implementation drains each table's queue oldest-first (*Inferred*; an implementation choice, not a specification guarantee); under that choice `position` and `observed_time` are non-decreasing within one process—the insertion-time order that Monahan's DuckDB post says small inserts leave, which it discusses for zone-map pruning rather than compression (A2.45). That order would give local monotonicity to `position` and `observed_time`, but leaves `tenant` and application columns interleaved in arrival order. ClickHouse (B1.5–B1.8), Abadi/C-Store (B3.4) and Vertica (B3.8) instead state that putting low-cardinality columns leftmost in the sort key lengthens runs across both those columns and secondary columns—at the cost of sorting work and turning `position` into a foreign-ordered (or only per-group ordered) column.
3. **Single run-wide counter vs per-series contiguous counters:** Because `Run.last_position` increments across all tables and tenants (`PositionsAreUniqueWithinARun`), even a perfectly arrival-ordered single-table segment sees non-unit gaps in `position` whenever sibling tables accept writes or this table's accepted rows are lost on a failed store (`lost_store_failed`). This contrasts with the dense per-series sequences on which constant-stride encodings compress best (`DoubleDelta` B1.10; Gorilla fixed intervals D1.1, though Gorilla also handles irregular intervals less efficiently, D1.18).
4. **No cross-process ordering vs global compacted order:** `ClockNeverMovesBackwards` (lines 1248–1254) holds only within one process, and `StoreSupersededKeyedRow` (lines 825–827) allows storage order to differ from position order. Comparable pipelines that ingest unsorted or multi-producer streams do not require globally sorted writes, but place ordering work differently: ClickHouse still sorts and compresses each insert into a part and leaves cross-part order to background merges (B1; insert-strategy page, the source of B1.20); TimescaleDB orders rows when it later compresses older chunks (B2.1, B2.12); Loki re-orders at flush (D3); and Iceberg lets streaming writers skip the default sort order when it is prohibitively expensive (D5.1), with sorting available as optional offline maintenance (D5).

---

## Fit of each comparable

By the rule in `CONTEXT.md` ("Citing a comparable", lines 35 and 45), a comparable **justifies** only when a reason its own authors stated fits this client with no *Inferred* step; otherwise it **informs**. Because every local storage format, encoding, sort order and hand-over wire format (open question 15) remains undecided here, DuckDB is only a leaning, and none of the twenty comparables shares this client's combination of an in-process host-safe library (`NeverFailsNeverBlocks`; `rough_ideas.md`, lines 23 and 38, instead places the writer outside the worker processes on the same instance), a single run counter across all tables and tenants, a bounded queue for each table from which the data writer takes batches of any size, row order and mix of tables whenever it chooses (`TakeBatch`, lines 770–779), irregular microsecond application events, and a pushed hand-over to an excluded downstream collector, **every comparable below `informs` only and none `justifies`**.

| Comparable | Stated why (cited) | Holds here | Does not hold here | Use |
| --- | --- | --- | --- | --- |
| **A1. Apache Parquet** | Per-column encodings/codecs across ratio/CPU spectrum (A1.1, A1.11); delta frame-of-reference (A1.6, A1.14); Dremel levels for nesting/omitting required levels (A1.25, A1.16); Variant shredding (A1.17); large row groups for sequential I/O/HDFS, small pages for single-row lookups (A1.23), `parquet-java` page size for compression (A1.19) | Typed flat columns with required/optional nulls and `json`; downstream object-storage analytics (`rough_ideas.md`; excluded from the specification, line 40, and the published format is open, `rough_ideas.md`, line 55) | README's recommended (not required) 512 MB–1 GB row groups for sequential I/O and HDFS (A1.23), which it notes need write-path buffering or a two-pass write, may strain host-process RAM—no writer-memory budget exists to establish a conflict (*Inferred*; measurement needed); no nested column type (`ColumnType`); on-disk and wire formats undecided; no time-series rationale stated | **informs** |
| **A2. DuckDB native *(leaning)*** | Lightweight encodings over general codecs for in-RAM CPU, execution visibility, exact fixed-block filling, small-block point reads (A2.6–A2.8, A2.34–A2.35); two-pass cache-resident segment analysis (A2.10); FOR for clustered Unix timestamps (A2.13); FSST/`DICT_FSST` for strings (A2.14, A2.17); ALP over Chimp/Patas for decimal floats (A2.24–A2.28); reader compatibility limits Parquet v2 defaults (A2.32) | Single-writer local database matches `OneDataWriter` if DuckDB *(leaning)* is chosen; Unix microsecond timestamps cluster in arrival order if each table's queue is drained oldest-first, which `TakeBatch` does not promise (*Inferred*) | DuckDB is a leaning, not a decision; the local databases serve no ad-hoc point queries, though the specification replaces keyed values and purges confirmed rows (`ReplaceKeyedValue`, `PurgeRow`; removal at open question 8's bound), which DuckDB's fixed-block rationale for deletes and updates (A2.35) bears on only if they become on-disk updates or deletes, a form the specification keeps private (`PrivateOnDiskForm`; *Inferred*); checkpoint CPU/RAM runs inside the host/instance process; no stated rationale for deferring compression to checkpoint | **informs** |
| **A3. Apache ORC** | Typed lightweight encodings + optional generic codec over RCFile blobs (A3.1, A3.10); independent 256 KiB chunks for skipping vs memory (A3.7–A3.8); nanosecond trailing-zero trimming (A3.6) | Typed columns with optional nulls (`PRESENT` omitted when non-null); memory-vs-chunk-size trade | Originated for 64–200 MB Hadoop batch stripes; v1 lacks lightweight float encoding; timestamps here are microseconds (not nanoseconds); local/downstream formats undecided | **informs** |
| **B1. ClickHouse MergeTree** | Sorted keys put identical values adjacent (B1.1); ascending-cardinality key order lengthens runs and avoids UUID-first penalty (B1.5–B1.8); codec CPU outweighed by I/O and `ZSTD` often makes specialized codecs redundant (B1.2–B1.4, B1.22); small parts compress poorly and raise merge load (B1.19); background adaptive selection keeps inserts unaffected (B1.11–B1.12); wire `LZ4` vs `ZSTD` for egress (B1.20) | Multi-tenant tables where low-cardinality columns exist alongside high-cardinality ones; small-batch compression vs merge overhead; wire codec vs egress trade | Dedicated DBMS server with background merge threads and query-serving primary indexes, not an in-process client library with `NeverFailsNeverBlocks`; `Nullable` cost specific to MergeTree's separate mask file; `LZ4`→`ZSTD(3)` 100 MiB rule has no stated why (*Inferred*); sorting a low-cardinality column such as `tenant` leftmost leaves the run-wide `position` ordered only within each group (*Inferred*); local and wire formats undecided | **informs** |
| **B2. TimescaleDB hypercore** | Columnar arrays group homogeneous values vs row-store TOAST (B2.11); ordering puts changing rows close (B2.1); high-cardinality `segmentby` starves 1,000-row batches (B2.3–B2.4, B2.9); UUIDv7 compressor exploits timestamp prefix (B2.8); recent chunks kept uncompressed for ingest & point queries (B2.12); regular-interval delta-of-delta (B2.13) | High-cardinality grouping (`tenant`) can starve per-group batch sizes (*Inferred*); UUIDv7 has a 48-bit time prefix (F1.1), though within one run `run.id` is one value carried once per hand-over (lines 1311–1312), so B2.8's compressor bears only where many runs' ids share a column downstream, outside the specification (*Inferred*); B2.12's ingest-rate reason for deferring compression bears here only on data-writer throughput, since the host's writes only enter a queue (`NeverFailsNeverBlocks`; `rough_ideas.md`, line 35), and is unmeasured (*Inferred*) | PostgreSQL heap/TOAST extension serving live SQL point queries and DML; fixed 1,000-row mini-batch has no stated rationale; this client's timestamps are irregular application events, not regular-interval series; local and wire formats undecided | **informs** |
| **B3. C-Store & Vertica** | Low-cardinality leftmost sort lengthens runs to the right (B3.4); WS left uncompressed as trivial relative to RS (B3.3); Huffman/Arithmetic rejected for in-DB decode CPU (B3.5); sorting exposes column compression on meter data (B3.8–B3.10) | General cardinality-vs-sort relationship; separating small write buffer from larger compressed read store | Multi-projection analytical DBMS with K-safe replication and dedicated storage servers; Vertica meter timestamps arrived at regular intervals unlike irregular application events here; C-Store's premise that WS is trivial in size relative to RS (B3.3) has no local counterpart, since the specification keeps the on-disk form private (`PrivateOnDiskForm`) and neither specifies nor measures a write-store/read-store split or their relative sizes, while uncompressed rows count against open question 8's bound (*Inferred*); sorting `tenant` leftmost leaves the run-wide `position` ordered only within each group (*Inferred*); local and wire formats undecided | **informs** |
| **B4. BigQuery Capacitor** | Optimal row reordering beats lexicographic sort on its 7-row illustration; width-weighted bounded approximation prioritizes wide columns while capping load time (B4.1–B4.4) | Highlights column-width weighting (e.g. wide `text`/`json` vs narrow integers) and bounding reorder CPU | Managed cloud warehouse controlling bulk load and immutable shards; load-time reordering destroys arrival order and adds write CPU; no compression ratios or time-series statements reported | **informs** |
| **C1. Zstandard** | Real-time zlib-level+ ratios with level-invariant decompression speed (C1.1–C1.2); small inputs lack history (C1.3–C1.4); window size trades ratio for decoder RAM, with RFC 8878 8 MB interoperability recommendation (C1.5–C1.7) | General small-input vs history trade-off and encoder-level vs decoder-window RAM mechanics apply to any byte-stream codec layer | General byte-stream codec benchmarked on Silesia files, not columnar time-series rows; whether a general codec is used locally or on the wire (OQ 15) is undecided | **informs** |
| **C2. LZ4** | Omits entropy coder for simplicity and speed (C2.5); acceleration/HC trade ratio for CPU while preserving decode speed (C2.1–C2.3); independent vs linked blocks trade small-block ratio for random access/parallelism (C2.4); hash memory trades ratio for cache locality (C2.7) | Fast, low-CPU, small-memory codec profile relevant whenever write-side CPU/RAM is tight | General byte-stream codec (64 KiB match limit, Silesia corpus); local and wire formats undecided | **informs** |
| **C3. Snappy** | Explicitly trades 20%–100% larger files than `zlib` fastest for ~10× speed (C3.1); 64 KiB framed chunks allow small fixed-size consumer buffers (C3.3) | Low-CPU, small-buffer codec profile relevant to host-safe or receiver-CPU-bounded hops | General byte-stream codec (32 KiB matching blocks, Google benchmark suite); local and wire formats undecided | **informs** |
| **D1. Prometheus & Gorilla** | Fixed-interval delta-of-delta + XOR on 64-bit floats, 2h block limit for diminishing returns vs short-range decode (D1.1–D1.4); 120 samples per chunk (D1.8); millisecond buckets widened (D1.6); Remote Write 2.0 keeps Snappy citing preliminary receiver CPU/memory tests and PRW 1.0 compatibility, and uses stateless per-request string interning to avoid stateful scaling (D1.11–D1.13, D1.17, D1.19) | Receiver-side decompression CPU and stateless vs stateful wire protocol trade-offs bear directly on pushed hand-overs (OQ 15) | Metric-only model (regular-interval 64-bit floats per labelled series) differs sharply from typed multi-column irregular time-series tables; TSDB runs in a dedicated server with local WAL replay; `observed_time` is in microseconds with repeats allowed (`ClockNeverMovesBackwards`), finer than the milliseconds for which Prometheus widened Gorilla's buckets (D1.6) | **informs** |
| **D2. OpenTelemetry & OTel Arrow** | SDK SIGs pick OTLP default for technical constraints (D2.2); collector batches after drops for compression (D2.3, D2.18); OTel Arrow converts large batches at an edge collector to cut internet transfer cost, splits tables to sort independently, uses adaptive schemas to save RAM, and avoids Parquet on the wire for online processing (D2.5–D2.9, D2.14–D2.16); batching trades RAM/latency/CPU (D2.12–D2.13) | Multi-hop producer → collector pipeline; per-tenant batching RAM multiplication (D2.4); independent per-table sorting vs mixed streams; batch size vs memory/latency trade | OTel Arrow Phase 1 sits in an edge collector with stateful gRPC streams (and Phase 2 is incubating and propagates acknowledgements with backpressure, whereas this client's writes never block, `NeverFailsNeverBlocks`); OTLP gives no stated rationale for client-side compression or `gzip`; this client buffers locally on disk before pushing | **informs** |
| **D3. Grafana Loki** | Compressing cut blocks in RAM cuts ingester memory TCO vs holding uncompressed order-agnostic chunks (D3.7–D3.9); `snappy`/`LZ4` avoid `gzip` query slowdowns (D3.2, D3.11–D3.12); high label cardinality shatters chunks and bloats indexes (D3.4–D3.6) | Shows how high-cardinality stream partitioning starves chunk fullness and how RAM TCO trades against compression timing | Stream-oriented log store (not columnar) with no chunk-rewriting compactor documented; uncompressed head-block rationale is *Inferred* and push-API Snappy has no stated why | **informs** |
| **D4. Apache Kafka** | Cross-message redundancy requires batching (D4.1, D4.3); shared binary format across producer, broker log and consumer avoids byte copying (D4.2, D4.7); compression level tunes CPU vs I/O (D4.5) | Directly informs batching-for-compression, producer RAM/latency costs, and shared compressed format across hops (OQ 15) | Byte-opaque message broker with replicated brokers and no producer-side local disk persistence; brokers still decompress every batch to validate it; no columnar encodings | **informs** |
| **D5. Apache Iceberg** | Streaming writers may skip default sort order when prohibitively expensive, recording actual `sort_order_id` per file (D5.1); offline compaction eliminates small-file metadata and file-open overhead (D5.3) | Directly informs deferring expensive sorting and small-file compaction from streaming ingest to downstream maintenance (`rough_ideas.md`) | Cloud lakehouse metadata layer over object storage, excluded from the client specification (line 40); states no compression-ratio rationale for sorting/Z-ordering or for its `zstd`/128 MB defaults | **informs** |
| **D6. Grafana Tempo** | Dictionary for repetitive strings and page skipping (D6.2), `zstd` for high-cardinality/long strings like UUIDs (D6.5), RLE for zero columns (D6.3), nested schema avoids duplicating resource attributes (D6.1), row-group size trades footer size vs search sharding (D6.8) | Per-column encoding heuristics (dictionary vs `zstd` for UUIDs/long strings) and compaction config-compatibility cost (D6.6), which bears only on downstream compaction outside the specification (line 40) and has no stated why | Dedicated trace ingester/compactor writing Parquet to object storage (excluded from client spec); preference for ingester-written Parquet over compactor conversion has no stated why (D6.4) | **informs** |
| **E1. Apache Arrow & IPC** | Trades disk/wire size away for zero-decode CPU-native layout and O(1) random access (E1.1–E1.3); REE keeps O(log n) access (E1.5); warns against double compression across transport/storage layers (E1.4); compression forfeits zero-copy mmap (E1.7) | Double-compression warning (E1.4) directly informs any design that compresses both on disk and on the wire (OQ 15); baseline example of giving up compression for CPU speed | In-memory analytical interchange prioritizing zero-copy random access, whereas this client's brief targets "Cheap, highly compressed logs" (`rough_ideas.md`, line 13) | **informs** |
| **E2. Lance** | Abolishes row groups to avoid runt pages vs excessive writer RAM (E2.1); requires transparent encodings in full-zip so individual values can be indexed without decompressing neighbours (E2.2–E2.5) | Highlights writer RAM cost of large row groups (relevant to bounded host RAM) | Built for multimodal AI/ML single-row random access; stable layouts lack delta encoding for monotonic columns; downstream query model here is analytical SQL, not vector random access | **informs** |
| **E3. BtrBlocks** | Rejects general-purpose codec layering over lightweight encodings for decompression speed (E3.1); 1% sampled per-block selection beats Parquet's static heuristics (E3.2, E3.6) | Challenges assuming a general-purpose codec layer is always worthwhile; sampled selection limits write CPU | Research data-lake format evaluated on BI tables on fast cloud storage; lacks delta/DoD and excluded date/timestamp columns from its Public BI subset (E3.4) | **informs** |
| **E4. Vortex** | Explicitly separates an analytical read-speed default strategy from a `Compact` (`ZStd` + `PCodec`) disk-size strategy (E4.1–E4.2) | Clean statement of the read-CPU vs disk-size trade-off | Extensible file format with no time-series or UUID statements and no dataset given for README benchmark claims; formats undecided here | **informs** |

---

## Which compression costs would fall inside the host's process

Under `transect-client.allium` (lines 1269–1270), the data writer runs as "the client's own thread" inside the host application process; under `rough_ideas.md` (lines 23 and 38), it sits outside the worker processes on the same application instance (VM or container). In either case, because the client must never harm the host application (`CONTEXT.md`, line 26; `NeverFailsNeverBlocks`), costs split sharply by where work runs:

- **Costs that fall inside the host process (or host container/VM):**
  1. **Write-side compression and analysis CPU:** Any codec compression (`ZSTD`, `LZ4`, `Snappy`, `gzip`), encoding analysis (such as the two-pass segment `final_analyze` that DuckDB *(leaning)* runs at checkpoint, A2.10), or client-side sorting/reordering (cf. ClickHouse client pre-sort B1, Capacitor B4.4) consumes CPU cycles on the host. Although `NeverFailsNeverBlocks` decouples individual application writes via bounded per-table queues, heavy writer CPU competes with host application threads for the instance's CPU (and its CPU quota, if the host is a Kubernetes pod, a leaning, `CONTEXT.md`, line 85) and slows queue draining—which can fill bounded queues and trigger `rejected_queue_full` drops.
  2. **Write-side buffering and codec RAM:** Buffering rows to fill large row groups, stripes or compression chunks (Parquet A1.3/A1.18, DuckDB A2.31, ORC A3.8, Lance E2.1), maintaining per-table or per-tenant pending batches (OTel Collector D2.4), or holding codec contexts/windows (Kafka D4.4, Zstd C1.5) draws from the host process's memory under the specification's placement, or from the instance memory it shares with the worker processes under `rough_ideas.md`'s—raising OOM risk if the host is a memory-capped Kubernetes pod (a leaning, `CONTEXT.md`, line 85).
  3. **Local disk consumption (open question 8):** Deferring compression or leaving local write buffers uncompressed (as in C-Store WS B3.3, TimescaleDB B2.12, or the WAL before checkpoint in DuckDB *(leaning)*, A2) can lower host codec CPU (unmeasured here) at the cost of larger unconfirmed local files, bringing the local database closer to open question 8's size bound (which drops oldest unconfirmed rows once hit) and, if the host is a Kubernetes pod (a leaning, `CONTEXT.md`, line 85), closer to ephemeral-storage eviction (`research/17-platform-facts.md`, C5).
  4. **Shutdown drain latency (open question 26):** Larger batches or slower compression/checkpoint flushes lengthen the time needed to finish the batch in hand when `establish` ends (*Inferred*). Open question 26 settles that this wait is bounded and leaves open what becomes of a batch unfinished at the bound and how it is counted; until it is decided, the rules model no bound, and the run ends only once the data writer has stopped (`NothingWaitsAtTheEnd`).
  5. **Wire-compression CPU on push (open question 15):** If the client compresses hand-over payloads at push time (as in Kafka producers D4, OTLP clients D2, or Remote Write senders D1), that CPU and scratch memory run on the instance: inside the host process under the specification's placement, beside the worker processes under `rough_ideas.md`'s.
  6. **Reading stored rows back for a hand-over (open question 15):** Building a pushed hand-over reads `offered_rows` (line 255) back out of the local databases; if they are stored compressed, and the hand-over form differs from the on-disk form or carries only part of a compressed block or page (A2.8), decoding them runs in the client on the instance, not only at the collector (*Inferred*; the specification does not say which thread builds a hand-over).
  7. **Purge granularity and batch loss (open question 8):** Purging is the data writer's work (`PurgeRow`, lines 925–936). Packing rows into larger compressed units can delay reclaiming space until a whole unit is purgeable, or require rewriting it on the instance; and holding rows longer to fill larger batches enlarges what one failed store loses (`FailureCostsOneBatch`), what every end of `establish` discards from the queues as `lost_shutdown` (`BeginClosing`, `DiscardQueuedRow`, `transect-client.allium` lines 946–962), how much of each table's bounded queue is in use (`rejected_queue_full`), and what a kill loses before storage (`KilledProcessLosesUncounted`) (*Inferred*).
- **Costs that stay outside the host process (collector and final object store, excluded from the specification):**
  1. **Collector receive and decompression CPU/RAM:** Decompressing pushed hand-overs (flagged as a receiver-side CPU and memory cost in Prometheus Remote Write 2.0's preliminary tests, D1.11–D1.12, and paid by Kafka brokers to validate batches, D4.2) and maintaining any stateful stream dictionaries or per-tenant collector batches (D2.4, D1.13).
  2. **Collector/compactor sorting, recompression and space amplification:** Re-sorting multi-instance rows, merging small parts/files, decompress-and-recompress cycles (ClickHouse merges B1, Iceberg `rewriteDataFiles` D5, Tempo compaction D6), temporary extra disk space while source and compacted blocks coexist (Prometheus `docs/storage.md`, D1), and compaction-group fragmentation across config changes (Tempo D6.6).
  3. **Analytical read/query decompression CPU:** Decompressing blocks/pages during SQL queries or tenant projection (DuckDB A2.8, Loki `gzip` under load D3.2, BtrBlocks E3.1, Vortex `Compact` E4.2).

---

## Follow-ups only a measurement could settle

Nothing was measured in this research. Every ratio, layout advantage or CPU/memory trade-off reported above is its source's claim on another system's workload. Settling any of the following for Transect requires running experiments on representative application data:

1. **Prototype 2 (`rough_ideas.md`, line 71): "Drain to columnar."**
   - *What to measure:* Drain lag under load, host-process CPU utilization, peak writer RSS memory, queue-full drop rate, and on-disk compression ratio.
   - *On what data:* Real application log rows and high-volume time-series tables carrying the client's added fields (`position`, `observed_time`, `attribution`, `tenant`, `namespace`/`name`) under realistic bursty write rates and multi-table interleaving.
2. **Row order: arrival order vs low-cardinality-first sort vs per-tenant sort.**
   - *What to measure:* Compressed size per column (especially `position`, `observed_time`, `tenant` and user payload columns), total file size, and sorting CPU + peak RAM (host-side vs collector-side).
   - *On what data:* Multi-tenant time-series tables across low (~10–100), medium (~1,000–10,000) and high (~100,000+) distinct tenant counts, comparing arrival order against `(tenant, observed_time)` and ascending-cardinality user keys.
3. **Uncompressed local storage vs lightweight encodings alone vs layered general-purpose codecs (`LZ4`, `Snappy`, `ZSTD(1)`, `ZSTD(3)`).**
   - *What to measure:* Compressed size, local disk footprint and space reclaimed by purging (open question 8), write throughput/CPU, peak memory, and downstream read/compaction CPU, resolving for this workload the disagreement between lightweight-only systems (DuckDB A2, BtrBlocks E3) and `ZSTD`-default systems (ClickHouse B1, Iceberg D5).
   - *On what data:* Representative time-series tables with mixed column types (`integer`, `float`, `text`, `timestamp`, `json`, optional columns).
4. **Compression behaviour of the client's added fields under real run patterns.**
   - *What to measure:* Compressed bytes per row for: (a) `position` under realistic multi-table write mixes and occasional dropped-batch gaps; (b) `observed_time` (irregular UTC microsecond timestamps with burst repeats) under FOR/bit-packing vs Delta vs Delta-of-Delta; (c) `tenant` across realistic cardinality and identifier formats (short names vs structured IDs vs UUIDs); and (d) `run.id` (UUIDv7) both single-run locally and multi-run after downstream compaction.
   - *On what data:* Traces of multi-table runs from real host services (single instance and multi-instance combined).
5. **Batch, row-group and chunk size under host memory and local-disk bounds.**
   - *What to measure:* Compression ratio curve, peak writer RAM, flush/checkpoint latency (bearing on open question 26), and local disk footprint (bearing on open question 8) across batch/row-group sizes (e.g. 1k, 10k, 64k, 122,880 rows).
   - *On what data:* Bursty and steady-state application traffic inside a memory-bounded container like the host the maintainer leans towards (an ephemeral Kubernetes pod, `CONTEXT.md`, line 85).
6. **`json` and long/high-entropy `text`/`bytes` columns.**
   - *What to measure:* Compressed size, write CPU, and downstream query cost comparing raw string + `ZSTD`, FSST/`DICT_FSST`, and shredded/subcolumn layouts (Parquet Variant A1.17, ClickHouse JSON B1.18).
   - *On what data:* Real application `json` log payloads, URLs, stack traces and high-entropy request/trace identifiers.
7. **Hand-over wire representation and double-compression cost (bearing on open question 15).**
   - *What to measure:* Network bytes transferred, host-process serialization/compression CPU, and collector receive/decompression/compaction CPU comparing: (a) shipping compressed local files verbatim, (b) shipping lightly encoded or uncompressed local batches with wire compression (`LZ4`/`Snappy`/`ZSTD`), and (c) shipping already-compressed files inside a compressed transport (testing Arrow's double-compression warning E1.4); and, for each, (d) offered rows grouped by table vs one mixed-table stream (D6.1, D2.8) and (e) per-hand-over string tables vs dictionaries kept across hand-overs (D1.13, D2).
   - *On what data:* Multi-instance hand-over streams matching the 5-to-15-minute freshness window and realistic network/collector topologies.

---

## What the findings bear on

This section reports how the findings bear on open question 15 and on design concerns outside `docs/specs/transect-client.allium`. It chooses no format, encoding, sort order or placement, and resolves no open question.

### Bearing on open question 15 (hand-over form; push settled)

Open question 15 asks: *"In what form is the hand-over carried? Settled: the client pushes it to the collector."* (`docs/specs/transect-client.allium`, line 1500). Nothing here answers it; five empirical trade-offs from the comparables bear on evaluating candidate hand-over forms:

1. **Same format as local storage vs distinct wire format (`CONTEXT.md`, line 88; `PrivateOnDiskForm`, line 1290):** Comparable pipelines demonstrate both designs. Sharing one compressed format across hops avoids recopying or re-encoding (Kafka D4.2/D4.7; Tempo's ingester also writes the Parquet blocks its compactor merges, D6.4, though the proposal states no why and that hop is server-side rather than a client push), but couples producer encoding choices to downstream storage and compaction rules (Tempo compacts a block only with others sharing its data encoding, format version and dedicated column configuration, so a configuration change splits compaction groups, D6.6). Decoupling wire format from storage format lets each hop optimize for its own bottleneck—fast wire codec (`LZ4`/`Snappy`) for host/collector CPU and denser encodings/codecs downstream (ClickHouse B1, Prometheus D1, OTLP/OTel Arrow D2)—at the cost of decoding and re-encoding wherever the forms differ: at the collector, and in the client on the instance if stored compressed rows are read into a different hand-over form ("Which compression costs would fall inside the host's process", item 6; *Inferred*).
2. **Double compression risk:** Arrow's specification (E1.4) states that compressing buffers when the transport or storage layer already compresses typically worsens performance without substantially improving compression ratios. Whether local files are already compressed therefore interacts directly with whether the hand-over transport applies its own compression.
3. **Host CPU vs collector CPU vs network bandwidth:** Prometheus Remote Write 2.0's authors (D1.11–D1.12) report preliminary tests, still to be repeated, in which stronger wire compression (`zstd`, `s2`) raised receiver CPU and memory, and record the unresolved concern that it moves cost from network egress to receiver compute, while ClickHouse (B1.20) switches from `LZ4` to `ZSTD` on the wire when bandwidth or egress costs dominate. For a pushed hand-over from many host instances to a few cluster collectors (`rough_ideas.md`, line 23), wire codec choice splits CPU across both sides.
4. **Stateless per-hand-over payloads vs stateful streams:** OTel Arrow (D2) achieves higher wire compression in part through stateful gRPC streams sharing schemas and dictionaries across batches, whereas Prometheus Remote Write 2.0 (D1.13) deliberately chose stateless per-request string interning to avoid stateful scaling complexity (such as TCP stickiness).
5. **Batch size and per-row table identifiers:** Kafka (D4.1, D4.3) and OTel Arrow (D2.5, D2.12) both tie compression to batching, since per-message compression misses cross-message redundancy (D4.1); only OTel Arrow reports that very small batches make columnar (Arrow) schema overhead prohibitive (`phase1-overview.md`). Additionally, `surface HandOver` exposes `run.id` and `run.last_position` once per run and each `TableDefinition` once per table, while also exposing `namespace` and `name` per offered row (lines 1311–1328); a wire representation that groups offered rows by table avoids repeating table names per row (comparable to Tempo's finding on nested vs flattened resource attributes, D6.1), whereas a single mixed-table stream repeats them as low-cardinality columns.

### Bearing outside the specification (local databases, collector compaction and final object storage)

`docs/specs/transect-client.allium` explicitly excludes the on-disk form of local databases (`PrivateOnDiskForm`, lines 42–43, 1290–1292) and the collector's internals, publishing, projection and object storage (line 40). No open question in `docs/specs/transect-client.allium` and no entry on `docs/project/open-decisions.md` addresses compression or a storage format; none is opened or closed here. Outside the specification, the findings bear on three boundaries:

- **Local databases (DuckDB cited as a leaning):** Leaving local databases lightly compressed or uncompressed could avoid host-process codec CPU and codec scratch memory, at the cost of larger local disk usage under open question 8's size bound; whether total writer CPU and buffering RAM fall is unmeasured, and Loki rejected holding uncompressed blocks because it raised memory use (D3.7–D3.9). Using an embedded columnar engine such as DuckDB *(leaning)* locally brings automatic per-segment lightweight compression (A2) at the cost of running checkpoint-time two-pass analysis and compression inside the host/instance process.
- **Collector and object-storage compaction:** Comparables split work between ingest and background maintenance differently: TimescaleDB keeps recent chunks uncompressed and compresses older ones later (B2.12); Iceberg lets streaming writers skip the default sort order (D5.1) and offers bin-packing and sorting as optional offline maintenance (D5.3, D5); ClickHouse still sorts and compresses each insert into a part, then merges parts and may adaptively recompress in the background (B1.11, B1.12, B1.19); Tempo's ingester writes encoded Parquet and its compactor merges like-encoded blocks (D6.4, D6.6). This bears on `rough_ideas.md`'s collector and object-storage compactor stages, while highlighting compaction's own costs: decompress-and-recompress amplification (B1), temporary extra disk while input and output blocks coexist (Prometheus `docs/storage.md`, D1), and schema/encoding-config compatibility constraints (D6.6).
- **Reader interoperability in object storage:** If final object-storage files are shared across independent SQL engines (`rough_ideas.md`, line 14), Parquet's history (DuckDB disabling Parquet v2 encodings by default for downstream reader compatibility, A2.32; `ALP` in Preview, A1; deprecated `LZ4`, A1) shows that format-supported encodings cannot be relied on until target readers support them.
