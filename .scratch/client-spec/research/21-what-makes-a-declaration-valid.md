# Research: what makes a declaration valid

- **Ticket:** `issues/21-research-what-makes-a-declaration-valid.md`. It bears on open questions 20 and 10 of `docs/specs/transect-client.allium`.
- **Sources read:** every source on 2026-12-02 (UTC), which was 2026-12-01 in the researcher's local time.
- **Web research:** authorised by the maintainer on 2026-12-01 for this ticket, for the agent working it, its survey subagents and its reviewers.
- **State of this file:** complete, handed back on 2026-12-01. The findings, up to "Files cited by path", were reviewed in two rounds at the first key moment. Fit and what the findings bear on were written after it. The whole file was reviewed in two rounds at the second key moment; the fixes from its last round were not reviewed again. After hand-back, at the maintainer's request, OpenTelemetry's Rust SDK switch was added to C2 and reviewed in one more round; that round's fixes were not reviewed again. The ticket's hand-back lists every finding.

## How the sources were checked

Three survey agents found the candidates, one per group of systems (telemetry libraries; schema languages and table formats; databases and stores), and saved raw text. The specifics they were given came from recall and were treated as leads to confirm or refute. The author then fetched every cited source again, independently:

- source and documentation files at a pinned tag or commit, through `raw.githubusercontent.com`;
- issue, pull request, comment and commit text through the GitHub REST API, and a quotation cited to one comment from that comment alone;
- Apache JIRA issues through JIRA's REST API;
- vendor pages as HTML, with the tags stripped.

Each quotation below was then checked by machine as a substring of that text, and each line anchor against where the quotation's first line falls. The short quotations inside sentences were checked the same way, against every fetched source and the specification. A file the text cites only by name and line range was fetched at the same pin, and the cited lines were read against the claim; "Files cited by path", near the end, gives each one's link. Where a survey had joined two passages that are apart in the source into one quotation, the passages are quoted separately here. A source line names the quotations under it, such as `(quoted as avro-1)`, and the text uses those labels to refer back to them. A quotation that matches only once line breaks, indentation, comment markers or Markdown markup are collapsed is still verbatim in its wording.

Versions were resolved from each project's releases or tags on the read date, not from memory. Where a project publishes no tags, the commit is named. A quotation from source code keeps the comment markers and escapes it has in the file.

Who is quoted is labelled: an author of the system (a maintainer, a member of the project, or the person who wrote the proposal or the page), a contributor, or a third party such as a user. For GitHub, the label follows the author association GitHub records, and "member" means a member of the project's GitHub organisation. JIRA records no such association; where a role is given for a JIRA commenter, the text says where it came from.

## What the specification proposes

What this ticket asks about, as the specification states it at commit `8e0b4d1`. Quoted, not judged.

- **Two refusals only.** "Until decided, the only declarations refused are one that omits the tenant scope and one that conflicts with an earlier declaration." (open question 20) In the rule: "A declaration that omits the tenant scope matches neither rule here, and neither does one that repeats a namespace and name with any difference: both fail loudly and change nothing." (comment above `rule DeclareTable`)
- **How a refusal looks.** "A declaration that is refused fails loudly and changes nothing: an exception in Python, an error result in Rust, never a panic." (`@guarantee LoudFailure`) "Declaring fails loudly because it runs at start-up, where the developer can see it." (`@guidance` of `surface Declaring`)
- **Columns.** "One declared column. A required column must be supplied by every row; an optional one may be absent." (`value ColumnDefinition`) A column has one of seven types: `enum ColumnType { boolean | integer | float | text | bytes | timestamp | json }`. "Columns are a set: two declarations that list the same columns in a different order are identical." (comment above `value TableDefinition`) "Columns are known by their names, and carry no ids." (`@guidance` of `surface Declaring`, decided in ticket 20)
- **The key.** "The key is the list of key column names of a keyed state table, and is empty for every other kind; it is compared as written, order included, until open question 20 is decided." (comment above `value TableDefinition`) The key's use: a slot is "one key of a keyed state table, within one tenant marking" (Vocabulary), and two rows share a slot when, among other things, `same_key(counters.table.definition, values, other.values)` (`shares_slot_with`), where "same_key(definition, a, b) says whether two rows of a keyed table carry the same key" (black box functions).
- **A row that does not fit.** "A missing required column, an unknown column or a value of the wrong type: the row is refused whole and nothing is converted." (comment above `rule RefuseInvalidRow`)
- **Fields the client adds.** The hand-over exposes, for each row, `namespace`, `name`, `position`, `observed_time`, `attribution`, `tenant` and `values` (`surface HandOver`). Whether a declared column may share one of those names is part of open question 20.
- **Names and namespaces.** "Within a confluence a table is known by its namespace and name (until open question 10 is decided)." (comment above `rule DeclareTable`) Open question 10: "Does every table belong to exactly one namespace, and is there a default namespace? Until decided, every declaration names one, and a table is known by its namespace and name." Open question 9, which this ticket does not research: "Should a namespace promise anything beyond a name? Until decided, it is a name only."

The specification says nothing today about which characters, lengths or cases a name may have, whether names are compared with case folded, which column types may form a key, whether a key column must be declared or required, or whether a declaration with two columns of one name is refused, though columns are known by their names.

## How the comparables map to a declaration

None of the comparables declares exactly what this client declares. Each section says what stands in for a table, a namespace, a column and a key in that system. The mapping is the researcher's.

- **Telemetry libraries** (C1, C2) declare a metric or instrument. Its name stands in for a table name, its label or attribute names for column names, and its whole label or attribute set for the key: every label is part of a series' identity, and none is declared as a key.
- **Schema languages** (C3, C4) declare a record or message type with named fields. They have no record key; Protocol Buffers' map keys are the nearest thing.
- **Table formats** (C5 to C8) declare a table schema, and some declare columns that identify a row.
- **Databases and stores** (C9 to C14) declare a table with `CREATE TABLE` or its like, and a primary or sorting key.

---
## Telemetry libraries

### C1. Prometheus: data model, client_golang, client_python and the server

**What it does.** Read at client_golang `v1.25.0`, client_python `v0.26.0`, `prometheus/common` `v0.74.0`, the server `v3.16.0`, the documentation in `prometheus/docs` at commit `9124693` and the proposals in `prometheus/proposals` at commit `5702051` (neither of the last two repositories publishes releases).

- **Names.** Metric and label names may be any UTF-8, and the old character set is now a recommendation. A label name beginning with `__` is reserved. An empty label value is the same as no label.

  Source: https://github.com/prometheus/docs/blob/9124693ff7c4fbd447c53af355dfd7c224a8f7c0/docs/concepts/data_model.md#L28-L32 (quoted as prom-1, prom-2, prom-3)

  > * Label names MAY use any UTF-8 characters.

  > * Label names beginning with `__` (two underscores) MUST be reserved for internal Prometheus use.

  > * Labels with an empty label value are considered equivalent to labels that do not exist.

  Names are compared exactly, with no case folding:

  Source: https://github.com/prometheus/prometheus/blob/v3.16.0/docs/querying/basics.md#L381-L384 (quoted as prom-4)

  > Names retain their exact spelling without Unicode normalization or case folding.

  In `prometheus/common`, both validation schemes refuse an empty name; client_python refuses an empty metric name, but its UTF-8 check lets an empty label name pass (`validation.py` L75-L92, read and not run). The UTF-8 scheme otherwise asks only that the name be valid UTF-8; the data model sets no length limit, and the server's per-scrape limit on label-name length is off by default (`label_name_length_limit`, default 0, `configuration.md` L145-L149, not quoted). client_golang's `NewDesc` now validates with the UTF-8 scheme whatever the process-wide setting says, as kakkoyun (MEMBER) wrote in the pull request that made the change:

  Source: https://github.com/prometheus/client_golang/pull/2051 (quoted as prom-5)

  > `NameValidationScheme` already defaults to `UTF8Validation`, so default behavior is unchanged. Users who set it to `LegacyValidation` no longer get that enforcement at metric/label/grouping construction; UTF-8 validation is more permissive, so no name that validates today starts failing.

  client_python rewrites a counter's name rather than refusing it: a trailing `_total` is removed, to be added again on exposition.

  Source: https://github.com/prometheus/client_python/blob/v0.26.0/prometheus_client/metrics.py#L25-L40 (quoted as prom-6)

  > if metric_type == 'counter' and full_name.endswith('_total'):
  >         full_name = full_name[:-6]  # Munge to OpenMetrics.

  For a consumer that cannot take UTF-8, names are rewritten at scrape, not refused: by default, every character outside the old set becomes `_` (`escaping_schemes.md` L37-L47 in `prometheus/docs`, not quoted).

- **Keys.** No key is declared. A series is identified by its metric name and its whole label set, every label value is a string, and an empty value counts as absent (prom-3). client_golang refuses a label name repeated across a metric's constant and variable labels, and sorts the names so that their order does not matter:

  Source: https://github.com/prometheus/client_golang/blob/v1.25.0/prometheus/desc.go#L143-L166 (quoted as prom-7, prom-8)

  > d.err = fmt.Errorf("duplicate label names in constant and variable labels for metric %q", fqName)

  > // Sort labelNames so that order doesn't matter for the hash.

  client_python's validation of label names, read and not run, has no check for a repeated name (`validation.py` L103-L113).

- **Collisions with names the library adds.** The client-library guidelines reserve the label names a histogram and a summary use themselves:

  Source: https://github.com/prometheus/docs/blob/9124693ff7c4fbd447c53af355dfd7c224a8f7c0/docs/instrumenting/writing_clientlibs.md#L182-L183 (quoted as prom-9)

  > A summary MUST NOT allow the user to set "quantile" as a label name, as this is
  > used internally to designate summary quantiles.

  Source: https://github.com/prometheus/docs/blob/9124693ff7c4fbd447c53af355dfd7c224a8f7c0/docs/instrumenting/writing_clientlibs.md#L207-L208 (quoted as prom-10)

  > A histogram MUST NOT allow `le` as a user-set label, as `le` is used internally
  > to designate buckets.

  Both clients refuse a `__` prefix in a label name (client_golang `labels.go` L133-L135; client_python `validation.py` L75-L91). client_python also refuses a metric whose name, or a name it derives by adding a suffix such as `_total` or `_bucket`, clashes with one already registered:

  Source: https://github.com/prometheus/client_python/blob/v0.26.0/prometheus_client/registry.py#L45-L94 (quoted as prom-11, prom-12)

  > """Get names of timeseries the collector produces and clashes with."""

  > raise DuplicateTimeseries(duplicates)

  client_golang checks fewer suffixes, and only when metrics are gathered, not at registration. client_python derives `_total`, `_created`, `_sum`, `_count`, `_bucket`, `_gsum`, `_gcount` and `_info`, each for the types that carry it (`registry.py` L83-L94, not quoted); client_golang checks only `_count`, `_sum` and `_bucket` beside a summary or a histogram (`registry.go` L856-L910, not quoted):

  Source: https://github.com/prometheus/client_golang/blob/v1.25.0/prometheus/registry.go#L853-L856 (quoted as prom-13)

  > // checkSuffixCollisions checks for collisions with the “magic” suffixes the
  > // Prometheus text format and the internal metric representation of the
  > // Prometheus server add while flattening Summaries and Histograms.

  The server attaches labels of its own (`job`, `instance`, target labels). When a scraped series already carries one, the server renames the scraped label by default, and `honor_labels` keeps the scraped value instead:

  Source: https://github.com/prometheus/prometheus/blob/v3.16.0/docs/configuration/configuration.md#L376-L396 (quoted as prom-14, prom-15)

  > # If honor_labels is set to "false", label conflicts are resolved by renaming
  > # conflicting labels in the scraped data to "exported_<original-label>" (for
  > # example "exported_instance", "exported_job") and then attaching server-side
  > # labels.

  > # Setting honor_labels to "true" is useful for use cases such as federation and
  > # scraping the Pushgateway, where all labels specified in the target should be
  > # preserved.

  The rename repeats the prefix until the name is free (`scrape.go` L683-L697, read and not run).

- **When the check runs.** client_golang does not fail at construction: `NewDesc` records the error, and `Register` returns it, or `MustRegister` panics.

  Source: https://github.com/prometheus/client_golang/blob/v1.25.0/prometheus/desc.go#L65-L67 (quoted as prom-16)

  > // err is an error that occurred during construction. It is reported on
  > 	// registration time.

  Its check for a histogram's reserved `le` runs when the histogram is built. For a `HistogramVec` that is when a child is first created, at first use; for a plain `Histogram` it is at construction (`histogram.go` L526-L553 and L1191-L1203, read and not run). client_python validates names in the constructor, which also registers the metric, so a refusal is raised from the constructor (`metrics.py` L102-L136). The client-library guidelines require label names to be validated. The paragraph that says so asks for label names to be given when a metric is created, and does not say when the validation runs:

  Source: https://github.com/prometheus/docs/blob/9124693ff7c4fbd447c53af355dfd7c224a8f7c0/docs/instrumenting/writing_clientlibs.md#L258-L262 (quoted as prom-17)

  > A client library MUST validate that label names meet
  > the [documented
  > requirements](/docs/concepts/data_model/#metric-names-and-labels).

  Downstream, the server fails a whole scrape on an invalid name:

  Source: https://github.com/prometheus/prometheus/blob/v3.16.0/scrape/scrape.go#L1911-L1917 (quoted as prom-18)

  > err = fmt.Errorf("invalid metric name or label names: %s", lset.String())

  The server's validation scheme can be set per scrape configuration (`utf8` by default, or `legacy`), and not turned off (`configuration.md` L168-L171). client_python lets a process return to the old character set through an environment variable (`validation.py` L9-L14).

- **Namespaces.** The data model has none. The client libraries' "namespace" and "subsystem" are optional parts joined into the metric name:

  Source: https://github.com/prometheus/docs/blob/9124693ff7c4fbd447c53af355dfd7c224a8f7c0/docs/instrumenting/writing_clientlibs.md#L289-L290 (quoted as prom-19)

  > Many client libraries offer setting the name in three parts:
  > `namespace_subsystem_name` of which only the `name` is mandatory.

  Source: https://github.com/prometheus/client_golang/blob/v1.25.0/prometheus/metric.go#L102-L129 (quoted as prom-20)

  > // BuildFQName joins the given three name components by "_". Empty name
  > // components are ignored.

  Once joined, the parts cannot be told apart: `a_b` with `c` gives the same name as `a` with `b_c` (Inferred from the code).

**Stated why.**

- For allowing any UTF-8, the UTF-8 proposal, by its owners:

  Source: https://github.com/prometheus/proposals/blob/5702051f059224f22a96f3c3a12cd7f05d7b08d3/proposals/0028-utf8.md#L17-L23 (quoted as prom-21, prom-22)

  > We wish to use Prometheus as a backing database for other metrics implementations like Open Telemetry that use Prometheus-illegal characters, like '`.`'.

  > The current recommendation for users wanting to handle invalid characters is to replace all those characters with underscores. This substitution cannot be reversed, creating the possibility for name collisions.

- For accepting that escaped names can collide, the migration proposal, by its owners:

  Source: https://github.com/prometheus/proposals/blob/5702051f059224f22a96f3c3a12cd7f05d7b08d3/proposals/0030-utf8-migration.md#L132-L150 (quoted as prom-29, prom-23, prom-23a, prom-30)

  > This is because collisions would occur at write time, when the colliding names are written to the database.

  > Therefore, behavior due to name collisions due to underscore replacement is undefined.

  > The short answer to avoiding this scenario is **don't do that**.

  > This situation seems contrived-enough that we are comfortable not supporting it.

- For giving up, in unquoted PromQL names, the dot that had been held back as a future operator, a later proposal, not implemented according to its status line, by its owner:

  Source: https://github.com/prometheus/proposals/blob/5702051f059224f22a96f3c3a12cd7f05d7b08d3/proposals/0094-unquoted-utf8-names.md#L35 (quoted as prom-24)

  > Dots have been reserved for potential future syntax, including histogram field access and metadata lookup. Existing metric and label naming needs should take precedence.

- For no longer applying the process-wide setting in client_golang's constructors, the pull request that made the change, by kakkoyun (MEMBER):

  Source: https://github.com/prometheus/client_golang/pull/2051 (quoted as prom-28)

  > `model.NameValidationScheme` is deprecated in prometheus/common. staticcheck flags each use, and under some golangci-lint cache states the suppressing `//nolint` directives are themselves reported as unused, which makes lint flaky.

- For reserving `le` and `quantile`: "used internally" (prom-9, prom-10). For reserving `__`: "internal Prometheus use" (prom-2).
- For keeping a registry consistent even after a metric is unregistered:

  Source: https://github.com/prometheus/client_golang/blob/v1.25.0/prometheus/registry.go#L127-L132 (quoted as prom-25)

  > The rationale here is that the same registry
  > 	// instance must only collect consistent metrics throughout its
  > 	// lifetime.

- For not checking that the metrics of a custom collector share one set of label names, the guidelines. The same section still requires label names themselves to be validated (prom-17):

  Source: https://github.com/prometheus/docs/blob/9124693ff7c4fbd447c53af355dfd7c224a8f7c0/docs/instrumenting/writing_clientlibs.md#L247-L253 (quoted as prom-26)

  > Metrics from custom collectors should almost always have consistent label
  > names. As there are still rare but valid use cases where this is not the case,
  > client libraries should not verify this.

**No stated rationale found** for case-sensitive names, for renaming a clashing scraped label rather than refusing it, for flattening the namespace into the name, or for validating at creation. Looked in `data_model.md`, `naming.md`, `writing_clientlibs.md`, `escaping_schemes.md`, proposals 0028, 0030 and 0094, the commit history of `desc.go`, and the history of the `honor_labels` paragraph, which was imported into the server's documentation in 2017 (commit `53a5f52224`) from older documentation that was not traced.

**Inferred why.** The server scrapes many targets and attaches `job` and `instance` itself, so a clash between a scraped label and one the server adds is routine, and renaming keeps the scrape. The server's documentation does not say this.

**Constraints behind the choice.** No declared columns: every label value is a string, and any label may be absent (prom-3). A pull model: the server scrapes many processes and adds labels of its own; the labels the library and the server add share one label set with the user's (prom-10, prom-14). Names are written in PromQL and the text exposition format, which needed a quoting syntax for names outside the old set (`0028-utf8.md` L19, not quoted). Data from old producers stays in storage for the database's retention period, which "could be years" (`0030-utf8-migration.md` L21). Escaping serves old backends and old query clients (`0028-utf8.md` L129-L135, not quoted). `prometheus/common` keeps its validation switch as "an escape hatch for emergency cases" (`metric.go` L39-L42, within prom-27's range). The client libraries run inside the host's process.

**Costs and dissent.**

- `prometheus/common` calls its own process-wide validation switch a possible mistake:

  Source: https://github.com/prometheus/common/blob/v0.74.0/model/metric.go#L32-L51 (quoted as prom-27)

  > That could have been a mistake, a separate
  > 	// Labels structure or package might have been a better choice.

- client_golang pull request 2051 dropped the old character set for users who had chosen it (prom-5). Its stated reason is that the setting is deprecated and the lint warnings it raised were flaky (prom-28).
- Proposal 0094, not implemented, would make the dot an ordinary character in unquoted PromQL names, giving up the reservation of the dot as a possible operator that proposal 0028 kept (`0028-utf8.md` L230, not quoted; prom-24). Proposal 0028 already allowed a dot in a quoted name.
- Escaped names that collide are left undefined (prom-23).

### C2. OpenTelemetry: specification, SDKs and Prometheus exporters

**What it does.** Read at the specification `v1.63.0` (its OTEPs are under `oteps/` there), semantic conventions `v1.45.0`, the Go SDK `v1.47.0` and its Prometheus exporter module `exporters/prometheus/v0.69.0`, the Python SDK `v1.45.3`, the Collector's contrib distribution `v0.166.0`, and `prometheus/otlptranslator` `v1.0.0`; and the Rust SDK `opentelemetry_sdk-0.33.1`, for its name check's switch only.

- **Names.** An instrument's name has a grammar, a length limit and no case:

  Source: https://github.com/open-telemetry/opentelemetry-specification/blob/v1.63.0/specification/metrics/api.md#L203-L220 (quoted as otel-1, otel-2)

  > instrument-name = ALPHA 0*254("_" / "." / "-" / "/" / ALPHA / DIGIT)

  > * They are not null or empty strings.
  > * They are case-insensitive, ASCII strings.
  > * The first character must be an alphabetic character.
  > * Subsequent characters must belong to the alphanumeric characters, '_', '.', '-',
  >   and '/'.
  > * They can have a maximum length of 255 characters.

  When two casings of one name meet, the first one seen is kept:

  Source: https://github.com/open-telemetry/opentelemetry-specification/blob/v1.63.0/specification/metrics/sdk.md#L1044-L1057 (quoted as otel-3)

  > When this happens, the Meter MUST return
  > an instrument using the first-seen instrument name and log an appropriate error
  > as described above.

  The Python SDK lowercases the name instead (`self.name = name.lower()`, `instrument.py` L88). Its maintainers said in 2023 that they would stop (opentelemetry-python issue 3207, comment by lzchen, CONTRIBUTOR); the issue is open and the code at `v1.45.3` still lowercases.

  An attribute's key, which stands in for a column name, has no grammar and keeps its case:

  Source: https://github.com/open-telemetry/opentelemetry-specification/blob/v1.63.0/specification/common/README.md#L194-L200 (quoted as otel-4)

  > - The attribute key MUST be a non-`null` and non-empty string.
  >   - Case sensitivity of keys is preserved. Keys that differ in casing are treated as distinct keys.

  A name given through a View is exempt from the grammar (`sdk.md` L384-L386); pull request 5094, by cijothomas (MEMBER), made this explicit after implementations diverged:

  Source: https://github.com/open-telemetry/opentelemetry-specification/pull/5094 (quoted as otel-25)

  > Implementations have diverged on this: .NET and Rust validate the View-provided name against the instrument name syntax (and reject/drop the stream on mismatch), while Go, Java, Python, and C++ pass it through without validation.

  On export to Prometheus, a name is rewritten rather than refused: "Discouraged characters in the metric name SHOULD be replaced with the `_` character" (`compatibility/prometheus_and_openmetrics.md` L503-L510, not quoted further).

- **Keys.** No key is declared. A stream is identified by its whole attribute set, and attribute values are typed, including floating point and byte arrays; empty values count:

  Source: https://github.com/open-telemetry/opentelemetry-specification/blob/v1.63.0/specification/metrics/data-model.md#L281-L306 (quoted as otel-5)

  > The `Metric` object contains individual streams, identified by the set
  > of `Attributes`.

  Source: https://github.com/open-telemetry/opentelemetry-specification/blob/v1.63.0/specification/common/README.md#L41-L63 (quoted as otel-6, otel-7)

  > - a primitive type: string, boolean, double precision floating point
  >   (IEEE 754-1985), or signed 64 bit integer,

  > AnyValues expressing an empty value, a numerical value of zero, an empty string,
  > or an empty array are considered meaningful and MUST be stored and passed on to
  > processors / exporters.

  That a boolean, floating-point, byte-array or map value can therefore be part of a stream's identity is Inferred from these two passages; no narrowing for metrics was found. A repeated attribute key is not refused; the later value overwrites the earlier:

  Source: https://github.com/open-telemetry/opentelemetry-specification/blob/v1.63.0/specification/common/README.md#L252-L261 (quoted as otel-8)

  > Setting an attribute with the same key as an
  > existing attribute SHOULD overwrite the existing attribute's value.

- **Collisions with names the library adds.** Attribute names beginning `otel.` are reserved for the specification (semantic conventions `naming.md` L211-L222); no SDK code read enforces it. A Prometheus exporter adds labels of its own, and the specification merges a clash rather than refusing it:

  Source: https://github.com/open-telemetry/opentelemetry-specification/blob/v1.63.0/specification/compatibility/prometheus_and_openmetrics.md#L795-L808 (quoted as otel-9)

  > This conversion, or other labels (e.g. `otel_scope_name`)
  > added by this specification, may cause different OpenTelemetry keys to map to
  > the same Prometheus key. In such cases, the values MUST be concatenated together,
  > separated by `;`, and ordered by the lexicographical order of the original keys.

  For scope attributes the rule is to drop:

  Source: https://github.com/open-telemetry/opentelemetry-specification/blob/v1.63.0/specification/compatibility/prometheus_and_openmetrics.md#L537-L548 (quoted as otel-10)

  > would conflict with `otel_scope_name`, `otel_scope_version`, or
  > `otel_scope_schema_url` MUST be dropped.

  The Go exporter and the Collector's exporter, read and not run, both drop a scope attribute named `name`, `version` or `schema_url`, the case otel-10 covers (`exporter.go` L659-L706 at `exporters/prometheus/v0.69.0`; `collector.go` L292-L304 and L328-L335 at `v0.166.0`; not quoted). The Go exporter merges clashes made by rewriting characters, in data-point and scope attributes alike (`exporter.go` L619-L697). The Collector's exporter merges them only among resource attributes, for `target_info` (`collector.go` L545-L556); it appends data-point and scope attribute names as rewritten, unmerged (`collector.go` L282-L304). A data-point attribute that becomes an added label's name, in either exporter, or a clash made by rewriting a data-point attribute, in the Collector's, gives a repeated label name, which client_golang turns into a descriptor error (C1), so the metric is reported as invalid or skipped when it is scraped (Inferred from `exporter.go` L258-L278 and L550-L566 at `exporters/prometheus/v0.69.0`, and `collector.go` L278-L327 and L619-L623 at `v0.166.0`). The pull request that widened the rule to added labels says the implementations follow it (pull request 4963, by dashpole, CONTRIBUTOR); for added labels that reading of the code does not bear it out. A maintainer flagged the case in review and left it for later:

  Source: https://github.com/open-telemetry/opentelemetry-specification/pull/4599#discussion_r2218569407 (quoted as otel-11)

  > I think that (probably in a separate PR) we should also document how to avoid collisions on the [metric attributes](https://github.com/open-telemetry/opentelemetry-specification/blob/main/specification/compatibility/prometheus_and_openmetrics.md#metric-attributes) e.g. something like

  That comment is by pellared (MEMBER).

- **When the check runs.** The API does not validate a name; the SDK should, when the instrument is created, and the specification leaves open what it returns:

  Source: https://github.com/open-telemetry/opentelemetry-specification/blob/v1.63.0/specification/metrics/api.md#L327-L330 (quoted as otel-12)

  > The API SHOULD NOT validate the `name`; that
  >   is left to implementations of the API, like the [SDK](sdk.md#instrument-name).

  Source: https://github.com/open-telemetry/opentelemetry-specification/blob/v1.63.0/specification/metrics/sdk.md#L1059-L1066 (quoted as otel-13)

  > If the instrument name does not conform to this syntax, the Meter SHOULD emit
  > an error notifying the user about the invalid name. It is left unspecified if a
  > valid instrument is also returned.

  The Go SDK returns the instrument together with the error:

  Source: https://github.com/open-telemetry/opentelemetry-go/blob/v1.47.0/sdk/metric/meter.go#L66-L79 (quoted as otel-14)

  > return i, validateInstrumentName(name)

  The Python SDK raises from the instrument's constructor:

  Source: https://github.com/open-telemetry/opentelemetry-python/blob/v1.45.3/opentelemetry-sdk/src/opentelemetry/sdk/metrics/_internal/instrument.py#L61-L82 (quoted as otel-15)

  > if result["name"] is None:
  >             # pylint: disable=broad-exception-raised
  >             raise Exception(_NAME_ERROR_MESSAGE.format(name))

  The same name registered twice with different identifying fields is not refused: a working instrument is returned and a warning emitted (otel-17 below). Downstream, the Collector's exporter logs a metric it cannot convert and skips it (`collector.go` L619-L623). No switch turns the name check off in the Go or Python SDK. The Rust SDK, read only for this, has one: built with the Cargo feature `experimental_metrics_disable_name_validation` (`Cargo.toml` L63, not quoted), its name check accepts any name, an empty one included:

  Source: https://github.com/open-telemetry/opentelemetry-rust/blob/opentelemetry_sdk-0.33.1/opentelemetry-sdk/src/metrics/meter.rs#L577-L581 (quoted as otel-30)

  > // No name restrictions when name validation is disabled

- **Namespaces.** Every instrument is created through a Meter, whose name is the instrumentation scope's name. An empty or missing name is invalid, gets no default, and is not refused:

  Source: https://github.com/open-telemetry/opentelemetry-specification/blob/v1.63.0/specification/metrics/sdk.md#L135-L138 (quoted as otel-16)

  > In the case where an invalid `name` (null or empty string) is specified, a
  > working Meter MUST be returned as a fallback rather than returning null or
  > throwing an exception, its `name` SHOULD keep the original invalid value, and a
  > message reporting that the specified value is invalid SHOULD be logged.

  The Go SDK warns and keeps the empty name (`provider.go` L70-L97); the Python SDK warns and returns a meter that records nothing (`_internal/__init__.py` L618-L620; that it records nothing is Inferred from its class, `NoOpMeter`). The scope name is one flat string; a dotted name is a convention, not a hierarchy. OTEP 0016 once proposed a "smart default" for a missing name (`oteps/0016-named-tracers.md` L56); the specification's current text keeps the invalid name instead, and when that changed was not traced. On export to Prometheus the scope becomes labels (`otel_scope_name` and others, otel-10), not a prefix of the metric name.

**Stated why.**

- For the meter as a namespace, OTEP 0016:

  Source: https://github.com/open-telemetry/opentelemetry-specification/blob/v1.63.0/oteps/0016-named-tracers.md#L101-L105 (quoted as otel-18)

  > Meter name is used as a namespace for all metrics created by it. This allows a telemetry library to register a metric using any name, such as `latency`, without worrying about collisions with a metric registered under the same name by a different library.

- For not refusing a duplicate registration, the SDK specification:

  Source: https://github.com/open-telemetry/opentelemetry-specification/blob/v1.63.0/specification/metrics/sdk.md#L1003-L1019 (quoted as otel-17)

  > Whenever this occurs, users still need to be able to make measurements with the
  > duplicate instrument. This means that the Meter MUST return a functional
  > instrument that can be expected to export data even if this will cause
  > [semantic error in the data
  > model](data-model.md#opentelemetry-protocol-data-model-producer-recommendations).

- For not throwing at all, except at initialisation, the error-handling principles:

  Source: https://github.com/open-telemetry/opentelemetry-specification/blob/v1.63.0/specification/error-handling.md#L5-L19 (quoted as otel-19, otel-20)

  > We assume that users would prefer to lose telemetry data rather than have the library significantly change the behavior of the instrumented application.

  > 2. The API or SDK MAY _fail fast_ and cause the application to fail on initialization, e.g. because of a bad user config or environment, but MUST NOT cause the application to fail later at runtime, e.g. due to dynamic config settings received from the Collector.

- For keeping the first-seen casing, notes from the specification SIG meeting, posted by MrAlias (CONTRIBUTOR). They give two principles and then the decision; that the principles are its reason is Inferred, as the notes give no "because":

  Source: https://github.com/open-telemetry/opentelemetry-specification/issues/3539#issuecomment-1609735726 (quoted as otel-21)

  > - Ideally we push the data as far down the processing/transmitting pipeline as possible. For example, if there is an exporter that restricts naming, ideally the data gets to that exporter and it is handled there
  > - We should provide a sane default and have users be able to change the behavior with a view if they want.
  >
  > The proposal we settled on is:
  >
  > - Handle case-insensitive instrument name conflicts that conflict when evaluated with case sensitivity for data streams by using the first value seen

  and jack-berg (MEMBER), preferring it to lowercasing:

  Source: https://github.com/open-telemetry/opentelemetry-specification/issues/3539#issuecomment-1650584183 (quoted as otel-22)

  > Producing two metric streams is unexpected - surely that isn't the spirit of the specification even if its currently ambiguous. I can make the case for converting to lower case, since that's what an implementation might do when converting to OTLP if the API was structured to accept a case insensitive string variant. Still, its more surprising than taking the first.

- For raising the length limit from 63 to 255, by trask (MEMBER):

  Source: https://github.com/open-telemetry/opentelemetry-specification/pull/3648 (quoted as otel-23, otel-24)

  > This limitation has been problematic in the Java and .NET communities (at least) where longer metric names are not uncommon:

  > but I didn't see any rationale in that PR for why that number was chosen.

- For keeping the grammar narrow, and for what the View exemption serves, dashpole (CONTRIBUTOR), in the discussion of pull request 5092 that pull request 5094 links:

  Source: https://github.com/open-telemetry/opentelemetry-specification/pull/5092#issuecomment-4454284674 (quoted as otel-29, otel-27)

  > The goal is for metrics from OTel instrumentation is generally to be compatible with all backends.

  > use Views (which have no naming restrictions) to keep whatever existing names they need to use for backwards-compatibility.

  and cijothomas (MEMBER), the author of pull request 5094, closing that discussion:

  Source: https://github.com/open-telemetry/opentelemetry-specification/pull/5092#issuecomment-4462080362 (quoted as otel-28)

  > #5094 (now approved) clarifies that View names are not subject to the instrument name syntax, so Views are the supported way to handle the use cases driving this PR (Windows perf-counter style names, legacy/third-party names).

- For the Rust SDK's switch, cijothomas (MEMBER), the author of pull request 5092, earlier in that discussion, on the users it serves:

  Source: https://github.com/open-telemetry/opentelemetry-specification/pull/5092#issuecomment-4452694942 (quoted as otel-31, otel-33, otel-32)

  > Their existing names come from third-party
  > libraries, legacy systems, OS-level counters, etc. — names they can't easily change.

  > They export to backends that already handle these names just fine

  > Similarly the OTel Rust
  > `experimental_metrics_disable_name_validation` feature flag was added for the same kind of user, and we'd love to be able to retire both of these hacks.

  The same person proposed the switch in 2025, "to unblock users" while waiting for "spec movement" (opentelemetry-rust issue 2527, comment by cijothomas, MEMBER); anujnegi270 (CONTRIBUTOR) wrote the pull request that added it (opentelemetry-rust pull request 2543, merged on 2025-02-05).

**No stated rationale found** for making instrument names case-insensitive, for the original 63-character limit (otel-24), for exempting View names from the grammar in the first place (otel-25 records only that implementations diverged; what the exemption serves is below), for merging a label clash rather than refusing or renaming it, or for the Python SDK raising. A maintainer, jack-berg (MEMBER), suspected the missing case rule in the data model was an oversight:

Source: https://github.com/open-telemetry/opentelemetry-specification/issues/3539#issuecomment-1577322266 (quoted as otel-26)

> I don't see any reference to case sensitivity of metric name in the metric data model document, or metric proto definitions... Perhaps this was an oversight?

The earlier text of the merge rule called the case "unlikely" (commit `62472705e1`, not quoted). Looked in: the specification files named above, OTEPs 0016, 0088 and 0108, pull requests 601, 1557, 3626, 3648, 3684, 4599, 4963 and 5094, issues 3422 and 3539, and opentelemetry-python issue 3207. The comment pull request 5094 links (pull request 5092, comment 4452823075) returns 404 from the GitHub API; the thread's later comments, and one earlier one (otel-31, otel-33, otel-32), were read. The same document gives a reason for a 63-character limit on an instrument's unit, fixed-size storage (`api.md` L229-L232, not quoted); it does not say the reason held for names.

**Inferred why.** The SDK is often loaded by mechanisms the application's owner does not control (`error-handling.md` L8-L10), which fits a rule against failing the host at runtime. The specification states the rule (otel-19, otel-20), not this link to it.

**Constraints behind the choice.** An API that libraries call inside the host's process. Many back ends with different name rules, which the SIG chose to handle in the exporters (otel-21). An SDK may fail only at initialisation (otel-20). Attribute keys are given with each measurement, not when the instrument is created; an advisory `Attributes` parameter, which implementations may ignore, recommends keys to keep (`api.md` L185-L190 and its section on advisory parameters, not quoted). The instrumentation scope is carried apart from a point's attributes; it becomes labels only on export to Prometheus (otel-10).

**Costs and dissent.**

- The SDKs diverged on case: the Python SDK still lowercases (above).
- Implementations diverged on validating View names until pull request 5094 (otel-25).
- The merge rule for added labels is not what the Go and Collector exporters do (Inferred, above), and a maintainer flagged the gap (otel-11).
- The Rust SDK's switch is one of two "hacks" its proposer would like to retire (otel-32). A pull request to remove it (opentelemetry-rust pull request 3517, by cijothomas, MEMBER) was closed unmerged on the day pull request 5092 was closed, and the switch is still in `opentelemetry_sdk-0.33.1` (otel-30). In the discussion of pull request 5092, dashpole (CONTRIBUTOR) opposed it:

  Source: https://github.com/open-telemetry/opentelemetry-specification/pull/5092#issuecomment-4454284674 (quoted as otel-34)

  > I don't think `experimental_metrics_disable_name_validation` is a good idea. We probably shouldn't allow disabling behavior mandated by the specification with feature flags. Not a big deal, but I would like to avoid that becoming a standard practice.

---
## Schema languages

### C3. Apache Avro

**What it does.** Read at `release-1.12.2`: the specification (`doc/content/en/docs/++version++/Specification/_index.md`) and the Java implementation. Avro has no key and adds no field of its own to a record.

- **Names.** The specification gives an ASCII grammar and compares names with case kept:

  Source: https://github.com/apache/avro/blob/release-1.12.2/doc/content/en/docs/%2B%2Bversion%2B%2B/Specification/_index.md#L187-L192 (quoted as avro-1, avro-2)

  > The name portion of the fullname of named types, record field names, and enum symbols must:
  >
  > * start with [A-Za-z_]
  > * subsequently contain only [A-Za-z0-9_]

  > Equality of names (including field names and enum symbols) as well as fullnames is case-sensitive.

  A type may not take a primitive type's name (`Schema.java` L814-L815: "Schemas may not be named after primitives"). Two fields of one record may not share a name (`Schema.java` L981-L984, read and not run). The Java parser's default validator accepts Unicode letters, wider than the specification; an ASCII-only validator exists and must be chosen:

  Source: https://github.com/apache/avro/blob/release-1.12.2/lang/java/avro/src/main/java/org/apache/avro/Schema.java#L1437-L1439 (quoted as avro-3)

  > public Parser() {
  >       this(NameValidator.UTF_VALIDATOR);
  >     }

  An alias need not be a valid name, so that a schema can move away from an invalid one:

  Source: https://github.com/apache/avro/blob/release-1.12.2/doc/content/en/docs/%2B%2Bversion%2B%2B/Specification/_index.md#L269 (quoted as avro-4)

  > Aliases should be valid names, but this is not required: any string is accepted as an alias. When aliases are used "to map a writer's schema to the reader's" (see above), this allows schema evolution to correct illegal names in old schemata.

- **When the check runs.** Names are checked when a schema is parsed. The validator is passed to the parser, and `NameValidator.NO_VALIDATION` turns the check off:

  Source: https://github.com/apache/avro/blob/release-1.12.2/lang/java/avro/src/main/java/org/apache/avro/Schema.java#L1441-L1444 (quoted as avro-5)

  > public Parser(final NameValidator validate) {
  >       this.validate = validate != null ? validate : NameValidator.NO_VALIDATION;

  The Java implementation turns name and default validation off when it reads the schema stored in a data file:

  Source: https://github.com/apache/avro/blob/release-1.12.2/lang/java/avro/src/main/java/org/apache/avro/JsonSchemaParser.java#L55-L65 (quoted as avro-6)

  > Schema.setValidateDefaults(false);
  >       ParseContext context = new ParseContext(NameValidator.NO_VALIDATION);

  The lead given to the survey, a `Parser.setValidate(false)` method, does not exist at this tag; the switch is the validator above.

- **Namespaces.** A namespace is optional. A name without one takes the enclosing type's namespace, or the null namespace if there is none, and a namespace may have several dotted levels:

  Source: https://github.com/apache/avro/blob/release-1.12.2/doc/content/en/docs/%2B%2Bversion%2B%2B/Specification/_index.md#L248-L254 (quoted as avro-7)

  > In this case the namespace is taken from the most tightly enclosing named schema or protocol, and the fullname is constructed from that namespace and the name.

  Source: https://github.com/apache/avro/blob/release-1.12.2/doc/content/en/docs/%2B%2Bversion%2B%2B/Specification/_index.md#L192 (quoted as avro-8)

  > A namespace is a dot-separated sequence of such names. The empty string may also be used as a namespace to indicate the null namespace.

**Stated why.** In AVRO-1022 (2012, still unresolved), Raymie Stata, its reporter, argued for keeping names ASCII, and Doug Cutting argued for tolerance and for not validating data already written. JIRA records no role. That Doug Cutting is an Avro committer is Unverified: it comes from the survey's recall, not from a fetched source.

Source: https://issues.apache.org/jira/browse/AVRO-1022 (quoted as avro-9, avro-10, avro-11, avro-14)

> One of the goals of Avro is to support specifications that interoperate well across languages.  Given all the variability in how different languages handle non-ASCII characters, I stand by what I said earlier: handling Unicode well In Avro is a lot of work, and doing it poorly (as we do now) just creates nasty interop problems.

> Java currently disables validation when reading a schema from a data file, since it's more important to be able to read the data.

> The Java feature that disables validation was added because there are schemas and data out there that do not conform to the spec but which Java should still be able to process.

> In these cases accepting liberally permits schemas to pass through Avro losslessly.  Strict validation is really only useful when a developer is the schema author.

AVRO-3680, by Ryan Skraba, gives the Python implementation the same off switch and says why the specification's rules matter:

Source: https://issues.apache.org/jira/browse/AVRO-3680 (quoted as avro-12)

> Currently, schemas that meet the specification rules are guaranteed to be interoperable.

AVRO-4314 (2026), by its reporter Ismaël Mejía, gives a reason for checking names when a schema is parsed rather than later: in C#, a name outside the specification reaches generated code.

Source: https://issues.apache.org/jira/browse/AVRO-4314 (quoted as avro-13)

> an out-of-spec name produces malformed or unexpected generated C# code.

**No stated rationale found** for case-sensitive names. Looked in the specification, `NameValidator.java` and its one commit (AVRO-3666), and AVRO-1022, AVRO-2501, AVRO-2645, AVRO-3666, AVRO-3680, AVRO-3833 and AVRO-4314. The mailing-list thread AVRO-3680 links was not fetched.

**Inferred why.** None beyond the stated reasons.

**Constraints behind the choice.** A data format read and code-generated in many languages. Schemas are stored in data files that outlive the code that wrote them.

**Costs and dissent.** The specification and the Java default have disagreed since 2012 (AVRO-1022). The specification concedes that tightened rules break schemas that once parsed ("Over time, rules and validations on schemas have changed", `_index.md` L271-L278).

Later in AVRO-1022 its reporter proposed that implementations accept names liberally and that developers generate them strictly, and avro-14 replies to that proposal:

Source: https://issues.apache.org/jira/browse/AVRO-1022 (quoted as avro-15)

> Thus, we recommend that Avro implementations, by default, accept schemas liberally.

### C4. Protocol Buffers

**What it does.** Read at `protocolbuffers/protobuf` `v36.2`, and the language guides in `protocolbuffers/protocolbuffers.github.io` at commit `7712b0c` (no releases). Protocol Buffers has no record key and adds no named field to a message; it reserves field numbers for itself.

- **Names.** An identifier is ASCII letters, digits and underscores, starting with a letter:

  Source: https://github.com/protocolbuffers/protocolbuffers.github.io/blob/7712b0c36f911534ef07b755900aa142efc39b9f/content/reference/protobuf/edition-2024-spec.md#L27-L45 (quoted as pb-1)

  > ident = letter { letter | decimalDigit | "_" }

  The compiler refuses two fields whose derived JSON names collide, such as `foo_bar` and `fooBar` (an example, not run), with a warning instead under legacy JSON handling and a switch at the descriptor pool for generated code:

  Source: https://github.com/protocolbuffers/protobuf/blob/v36.2/src/google/protobuf/descriptor.cc#L6215-L6310 (quoted as pb-2)

  > "The %s JSON name of field \"%s\" (\"%s\") conflicts "
  >           "with the %s JSON name of field \"%s\"%s.",

  A name listed as `reserved` cannot be reused, and that check is the compiler's only, with one exception (research 15, C12):

  Source: https://github.com/protocolbuffers/protocolbuffers.github.io/blob/7712b0c36f911534ef07b755900aa142efc39b9f/content/programming-guides/editions.md#L263-L273 (quoted as pb-3)

  > Reserved names affect only the protoc compiler behavior and not runtime
  > behavior, with one exception:

- **Keys.** No record key. A map field's key, the nearest thing, may be any integral or string type, including `bool`, but not floating point or `bytes`:

  Source: https://github.com/protocolbuffers/protocolbuffers.github.io/blob/7712b0c36f911534ef07b755900aa142efc39b9f/content/programming-guides/editions.md#L1648-L1651 (quoted as pb-4)

  > ...where the `key_type` can be any integral or string type (so, any
  > [scalar](#scalar) type except for floating point types and `bytes`).

- **Collisions with numbers the library reserves.** Field numbers 19000 to 19999 are the implementation's, and the compiler refuses them:

  Source: https://github.com/protocolbuffers/protocolbuffers.github.io/blob/7712b0c36f911534ef07b755900aa142efc39b9f/content/programming-guides/editions.md#L66-L72 (quoted as pb-5)

  > -   Field numbers `19,000` to `19,999` are reserved for the Protobuf
  >     implementation. The Protobuf compiler will complain if you use one of these
  >     reserved field numbers in your message.

- **When the check runs.** Names and JSON-name clashes are checked by the descriptor builder, which runs when the compiler compiles a file and when a runtime builds a descriptor pool (`descriptor.cc`). The reserved-number check runs in the compiler only, since 2023 (stated why below).
- **Namespaces.** A file's `package` is optional, and packages nest:

  Source: https://github.com/protocolbuffers/protocolbuffers.github.io/blob/7712b0c36f911534ef07b755900aa142efc39b9f/content/programming-guides/editions.md#L1699-L1702 (quoted as pb-6)

  > You can add an optional `package` specifier to a `.proto` file to prevent name
  > clashes between protocol message types.

**Stated why.**

- For recommending a package even where it changes no generated code:

  Source: https://github.com/protocolbuffers/protocolbuffers.github.io/blob/7712b0c36f911534ef07b755900aa142efc39b9f/content/programming-guides/editions.md#L1743-L1753 (quoted as pb-7)

  > it is still strongly recommended to
  > specify the package for the `.proto` file, as otherwise it may lead to naming
  > conflicts in descriptors and make the proto not portable for other languages.

- For moving the reserved-number check out of the runtime, a commit by the Protobuf Team Bot, which exports Google's internal commits:

  Source: https://github.com/protocolbuffers/protobuf/commit/f2af6b94a8 (quoted as pb-8)

  > The runtime should work with all the fields, so that older binaries can load
  > descriptors made by newer protoc.

- For the switch on JSON-name clashes, a commit by Mike Kruskal:

  Source: https://github.com/protocolbuffers/protobuf/commit/4950dce199 (quoted as pb-9)

  > This is most useful for generated protos where the descriptors can't be easily modified.

- For the style rule on underscores, which the compiler enforces by default from Edition 2024 and not before (pb-11), names that collide once each language converts them to its own case style:

  Source: https://github.com/protocolbuffers/protocolbuffers.github.io/blob/7712b0c36f911534ef07b755900aa142efc39b9f/content/programming-guides/style.md#L62-L85 (quoted as pb-10)

  > By using underscores only before letters, it avoids situations where names may
  > be distinct in one style, but would collide after they are transformed into one
  > of the other styles.

  Source: https://github.com/protocolbuffers/protocolbuffers.github.io/blob/7712b0c36f911534ef07b755900aa142efc39b9f/content/editions/features.md#L214-L215 (quoted as pb-11)

  > Edition 2024 defaults to `STYLE2024`, so an override is needed to keep the
  > non-conformant field name:

- For `reserved` names, that names are serialized in the text and JSON encodings ("Reusing an old field name later is generally safe, except when using TextProto or JSON encodings where the field name is serialized", `editions.md` L263-L268).

**No stated rationale found** for the reserved range 19000 to 19999, or for excluding floating point and `bytes` from map keys. Looked in `editions.md`, `proto3.md`, `json.md`, `style.md`, `edition-2024-spec.md`, the commits on `descriptor.cc` from 2022-06 to 2023-02, issue 5063 and pull request 10750.

**Inferred why.** A name must survive translation into each generated language and into JSON, so a clash after translation is refused at compile time (Inferred from pb-2 and pb-10 together).

**Constraints behind the choice.** Code generated for many languages; a wire format that identifies fields by number; old binaries must load descriptors made by a newer compiler (pb-8).

**Costs and dissent.** The JSON-name check was merged, reverted and merged again with a switch, because it broke code downstream (issue 5063; commit `4950dce199`). Legacy JSON handling still turns the clash into a warning, with a TODO to make it an error (`descriptor.cc`).

---
## Table formats

### C5. Apache Iceberg

**What it does.** Read at `apache-iceberg-1.12.0`: the table specification (`format/spec.md`), the Java API and core, and the REST catalog's OpenAPI description.

- **Names.** The specification sets no character, length or case rule for a column name. A column is found by its field id, not its name:

  Source: https://github.com/apache/iceberg/blob/apache-iceberg-1.12.0/format/spec.md#L400 (quoted as ice-1)

  > Columns in Iceberg data files are selected by field id. The table schema's column names and order may change after a data file is written, and projection must be done using field ids.

  Where a name is not valid in Avro, Iceberg rewrites it in the Avro file and keeps it in the table:

  Source: https://github.com/apache/iceberg/blob/apache-iceberg-1.12.0/core/src/main/java/org/apache/iceberg/avro/AvroSchemaUtil.java#L495-L546 (quoted as ice-2)

  > public static String makeCompatibleName(String name) {
  >     if (!validAvroName(name)) {
  >       return sanitize(name);
  >     }
  >     return name;
  >   }

  Two fields with the same full name are refused when the schema is built (`IndexByName.java` L212-L219: "Invalid schema: multiple fields for name"). Case is a reader's option: two names that differ only in case are accepted, and fail only when a case-insensitive index is first built (`TypeUtil.java` L238-L259: "Cannot build lower case index: %s and %s collide"; that the index is built lazily is read from `Schema.java` L236-L240, not run).

- **Keys.** A schema may name identifier fields, by which two rows are the same entity. They must be required and primitive, and may not be floating point:

  Source: https://github.com/apache/iceberg/blob/apache-iceberg-1.12.0/format/spec.md#L430-L436 (quoted as ice-3, ice-4, ice-5)

  > A schema can optionally track the set of primitive fields that identify rows in a table, using the property `identifier-field-ids` (see JSON encoding in Appendix C).

  > Two rows are the "same"---that is, the rows represent the same entity---if the identifier fields are equal. However, uniqueness of rows by this identifier is not guaranteed or required by Iceberg and it is the responsibility of processing engines or data providers to enforce.

  > Identifier fields may be nested in structs but cannot be nested within maps or lists. Float, double, and optional fields cannot be used as identifier fields and a nested field cannot be used as an identifier field if it is nested in an optional struct, to avoid null values in identifiers.

  Against this client's seven types, read from the check in `Schema.java` and not run: boolean, integer, text, bytes and timestamp may be identifier fields; float may not; a JSON-like value (variant, map, list) may not, being no primitive. The identifier fields are a set, so their order is not recorded and a column cannot repeat; an empty set is allowed (`Schema.java` L100, L116 and L151-L158). An identifier field must exist in the schema (`Schema.java` L165-L168). Two schemas compare their identifier fields as sets (`sameSchema`, `Schema.java` L518-L521, read and not run).

- **Collisions with names the format adds.** Iceberg reserves field ids, not names, for its metadata columns:

  Source: https://github.com/apache/iceberg/blob/apache-iceberg-1.12.0/format/spec.md#L438-L440 (quoted as ice-6)

  > Iceberg tables must not use field ids greater than 2147483447 (`Integer.MAX_VALUE - 200`). This id range is reserved for metadata columns that can be used in user data schemas, like the `_file` column that holds the file path in which a row was stored.

  No check in the specification, `Schema.java`, `SchemaUpdate.java` or `TableMetadata.java` refuses a user column named like a metadata column (`_file`, `_pos`, `_row_id` and others); a search of those files found none. In Spark, a user column with such a name hides the metadata column (Inferred from Iceberg's `BaseSparkTable.java`, which does not override Spark's default; see C8).

- **When the check runs.** The identifier rules are checked when a `Schema` is constructed, with no switch to turn them off:

  Source: https://github.com/apache/iceberg/blob/apache-iceberg-1.12.0/api/src/main/java/org/apache/iceberg/Schema.java#L163-L182 (quoted as ice-7)

  > "Cannot add field %s as an identifier field: must not be float or double field",

  They moved into the constructor in pull request 2943 (by ismailsimsek, CONTRIBUTOR). A clash of names by case shows only at the first case-insensitive lookup (above).

- **Namespaces.** A namespace has any number of levels, and the empty namespace is a valid value in the Java API; a table identifier always carries a namespace, possibly empty, and a non-empty name:

  Source: https://github.com/apache/iceberg/blob/apache-iceberg-1.12.0/api/src/main/java/org/apache/iceberg/catalog/Namespace.java#L29-L50 (quoted as ice-8)

  > private static final Namespace EMPTY_NAMESPACE = new Namespace(new String[] {});

  Source: https://github.com/apache/iceberg/blob/apache-iceberg-1.12.0/api/src/main/java/org/apache/iceberg/catalog/TableIdentifier.java#L37-L58 (quoted as ice-9)

  > Preconditions.checkArgument(
  >         name != null && !name.isEmpty(), "Invalid table name: null or empty");
  >     Preconditions.checkArgument(namespace != null, "Invalid Namespace: null");

  The REST description calls a namespace "one or more levels" but sets no minimum on the array (`rest-catalog-open-api.yaml` L2379-L2421); whether servers accept an empty one was not determined. A namespace level may not contain the NUL character (`Namespace.java` L31-L32), which pull request 3938 reserved as a separator; the REST specification at this tag uses `0x1F` by default instead (`rest-catalog-open-api.yaml` L275-L277).

**Stated why.** All from GitHub, where each speaker below is recorded as CONTRIBUTOR.

- For excluding float and double, Ryan Blue (rdblue), the author of the pull request that added the sentence to the specification:

  Source: https://github.com/apache/iceberg/pull/2654#discussion_r652201213 (quoted as ice-10)

  > I'm going to update this so that float and double columns aren't allowed. I think there are too many issues if we were to allow them and implementations would probably have bugs handling signalling NaN values and -0. We already don't allow floating points in some places where they make little sense (like bucket partitioning) so I think being conservative here is the right call.

- For excluding optional fields, aokolnychyi raised it (ice-11) and rdblue, the author of the pull request, answered (ice-12):

  Source: https://github.com/apache/iceberg/pull/2654#discussion_r651436461 (quoted as ice-11)

  > This seems a bit controversial as columns in a primary key are never nullable (even though identity fields are not technically a primary key) and null is never equal to null in SQL.

  Source: https://github.com/apache/iceberg/pull/2654#discussion_r652200065 (quoted as ice-12)

  > If we supported default values, then I think we would choose to avoid the ambiguity and only allow required columns.

  The first draft allowed optional identifier fields; the same pull request removed them.

- For allowing boolean, no reason. danielcweeks proposed excluding it, and it was kept:

  Source: https://github.com/apache/iceberg/pull/2654#discussion_r652743384 (quoted as ice-13)

  > I agree it makes sense to exclude types that don't make sense:  float, double, and possibly even boolean (since you could effectively only have three records: true, false, and null.

- For calling them identifier fields rather than a primary key, jackye1995, the author of the pull request that introduced them:

  Source: https://github.com/apache/iceberg/pull/2354#discussion_r598210919 (quoted as ice-14)

  > 1. primary key: used in db systems and implies enforcing uniqueness, which does not fit Iceberg use case

- For refusing NUL in a namespace, kbendick, the author of pull request 3938:

  Source: https://github.com/apache/iceberg/pull/3938 (quoted as ice-15)

  > In the REST catalog, we have decided to use a null byte character to delimit certain portions of a `Namespace`.

**No stated rationale found** for leaving column names without rules, for leaving case to the reader, or for not refusing a user column named like a metadata column. Looked in `format/spec.md`, the history of its identifier paragraph back to pull request 2654, pull requests 2354, 2943, 3938 and 4535, and `Schema.java`, `SchemaUpdate.java`, `TableMetadata.java` and `MetadataColumns.java`. The mailing-list design thread on row identifiers was not fetched.

**Inferred why.** Because columns are found by id (ice-1), a name need not be valid in any file format, and metadata columns can be kept apart from data columns by id rather than by name. The specification does not draw either conclusion.

**Constraints behind the choice.** An open table format read and written by many engines, which differ in their name and case rules. Equality deletes and upserts compare identifier values across implementations (ice-10). Columns are found by field id, not by name (ice-1).

**Costs and dissent.** Optional identifier fields were allowed and then removed (ice-12). Boolean was questioned and kept (ice-13). A schema whose names differ only in case is accepted and fails later for a case-insensitive reader (Inferred from the lazy index).

### C6. Delta Lake

**What it does.** Read at `v4.4.1`. Two layers are kept apart: the protocol (`PROTOCOL.md`), which every Delta client must follow, and the reference implementations, delta-spark and Delta Kernel, which check more than the protocol states. Delta has no primary key.

- **Names.** The protocol sets no character rule for a column name. delta-spark refuses some characters unless column mapping is on:

  Source: https://github.com/delta-io/delta/blob/v4.4.1/spark/src/main/resources/error/delta-error-classes.json#L1785-L1791 (quoted as delta-1)

  > "Found invalid character(s) among ' ,;{}()\\n\\t=' in the column names of your schema.",

  Column names are compared with case folded, and two that differ only in case are refused, in both implementations (Kernel `SchemaUtils.java` L58-L87; delta-spark `SchemaMergingUtils.scala` L109-L128, `caseSensitive: Boolean = false`). This is not stated in the protocol. Kernel refuses a schema with no columns (`SchemaUtils.java` L63).

- **Keys.** None. Partition columns are a list of names, and a type that cannot be compared cannot be one:

  Source: https://github.com/delta-io/delta/blob/v4.4.1/PROTOCOL.md#L1926 (quoted as delta-2)

  > **Unsupported:** Variant is not a comparable data type, so it cannot be included in a partition column.

- **Collisions with names the system adds.** Change Data Feed adds three columns to what it reads out. delta-spark refuses to turn it on for a table that already has one of those names, and refuses to add such a column later:

  Source: https://github.com/delta-io/delta/blob/v4.4.1/spark/src/main/resources/error/delta-error-classes.json#L2949-L2955 (quoted as delta-3)

  > "Unable to enable Change Data Capture on the table. The table already contains",
  >       "reserved columns <columnList> that will",
  >       "be used internally as metadata for the table's Change Data Feed. To enable",
  >       "Change Data Feed on the table rename/drop these columns.",

  For row tracking the protocol does the opposite: the system's column name is chosen per table so that it matches no user column.

  Source: https://github.com/delta-io/delta/blob/v4.4.1/PROTOCOL.md#L1758-L1761 (quoted as delta-4)

  > - The assigned column names must be unique. They must not be equal to the name of any other column in the table's schema.
  >     The assigned column names must remain unique in all future versions of the table.

- **When the check runs.** delta-spark checks names, case duplicates and the Change Data Feed columns when a transaction changes a table's metadata: on create, on alter and when a feature is turned on (`OptimisticTransaction.scala` L1005-L1025 and L1474-L1480; which commands reach these paths was not traced). The check of partition-column names can be made non-fatal by a SQL setting (`DELTA_PARTITION_COLUMN_CHECK_ENABLED`).
- **Namespaces.** The protocol has none. A table is a directory:

  Source: https://github.com/delta-io/delta/blob/v4.4.1/PROTOCOL.md#L175 (quoted as delta-5)

  > A Delta table is stored within a directory and is composed of the following different types of files.

  Namespaces belong to the catalog, which the protocol treats as an outside party; catalog naming rules were not examined.

**Stated why.**

- For the character rule, a source comment, introduced in 2020 by commit `79d75454b9`, whose message cites a Databricks-internal ticket:

  Source: https://github.com/delta-io/delta/blob/v4.4.1/spark/src/main/scala/org/apache/spark/sql/delta/schema/SchemaUtils.scala#L1365-L1369 (quoted as delta-6)

  > * Verifies that the column names are acceptable by Parquet and henceforth Delta. Parquet doesn't
  >    * accept the characters ' ,;{}()\n\t='.

- For column mapping, the protocol:

  Source: https://github.com/delta-io/delta/blob/v4.4.1/PROTOCOL.md#L967-L968 (quoted as delta-7)

  > Delta can use column mapping to avoid any column naming restrictions, and to support the renaming and dropping of columns without having to rewrite all the data.

- For refusing the Change Data Feed names, the error itself: they will "be used internally as metadata" (delta-3).

**No stated rationale found** for comparing names with case folded, for the off switch on partition-column names, or for reserving the Change Data Feed names rather than renaming its columns. Looked in `PROTOCOL.md`, the history of `SchemaUtils.scala` L1365-L1386 (commits `79d75454b9`, `1fcb1dacc8`, `8427f8115e`, `19a45676d5`, all citing internal tickets), `delta-error-classes.json`, `CDCReader.scala`, `CDCReaderBase.scala`, `OptimisticTransaction.scala`, `SchemaMergingUtils.scala` and Kernel's `SchemaUtils.java`.

**Inferred why.** Change Data Feed puts its three columns beside the user's in what it reads out, so a user column of the same name would be ambiguous there.

**Constraints behind the choice.** Data stored as Parquet, written first by Spark with a Hive metastore. Column mapping separates the displayed name from the name in the file.

**Costs and dissent.** The Parquet format states no rule on names:

Source: https://github.com/apache/parquet-format/blob/apache-parquet-format-2.14.0/src/main/thrift/parquet.thrift#L539-L540 (quoted as parquet-1)

>   /** Name of the field in the schema */
>   4: required string name;

So the reason Delta states (delta-6) is not found in the Parquet format specification; whether parquet-java refuses those characters was not checked, and where the rule came from was not determined. Spark removed its own copy of the check in 3.3.0 (SPARK-27442), where Wenchen Fan wrote (that he is a Spark committer is Unverified, from the survey's recall):

Source: https://issues.apache.org/jira/browse/SPARK-27442 (quoted as spark-1)

> It's OK for Spark to forbid special chars in the column name, but when we read existing parquet files, there is no point to forbid it at the Spark side.

Once a table uses such names, column mapping cannot be removed (`DELTA_INVALID_COLUMN_NAMES_WHEN_REMOVING_COLUMN_MAPPING`, `delta-error-classes.json` L1807-L1815).

### C7. Apache Paimon: primary-key tables

**What it does.** Read at `release-2.1.1` (source, and documentation under `docs/docs/`). A primary-key table keeps one row for each key by merging sorted runs. The table's merge engine sets what that row holds: by default, `deduplicate`, the latest row; otherwise the first row, the non-null fields updated, or each field aggregated. Which row is latest follows Paimon's record ordering, which a sequence field can set (`merge-engine/index.md` L29-L45, not quoted).

- **Names.** A column may not take a system field's name or start with `_KEY_`:

  Source: https://github.com/apache/paimon/blob/release-2.1.1/paimon-core/src/main/java/org/apache/paimon/schema/SchemaValidation.java#L311-L326 (quoted as paimon-1)

  > "Field name[%s] in schema cannot be exist in %s",

  Source: https://github.com/apache/paimon/blob/release-2.1.1/paimon-api/src/main/java/org/apache/paimon/table/SpecialFields.java#L76-L104 (quoted as paimon-2)

  > public static final String KEY_FIELD_PREFIX = "_KEY_";

  The comparison is exact and keeps case. Duplicate column names are refused, compared exactly (`Schema.java` L139-L145). Whether a catalog compares names with case folded is a catalog option, `case-sensitive`, with no default (`CatalogOptions.java` L171-L176). A `$` in a table name is read as a separator for system tables and branches (`Identifier.java` L56).

- **Keys.** A key column must be declared, may not repeat, and may not be of a nested or non-comparable type:

  Source: https://github.com/apache/paimon/blob/release-2.1.1/paimon-api/src/main/java/org/apache/paimon/schema/Schema.java#L161-L174 (quoted as paimon-3, paimon-4)

  > "Primary key constraint %s must not contain duplicate columns. Found: %s",

  > "Table column %s should include all primary key constraint %s",

  Source: https://github.com/apache/paimon/blob/release-2.1.1/paimon-core/src/main/java/org/apache/paimon/schema/SchemaValidation.java#L141-L150 (quoted as paimon-5)

  > public static final List<Class<? extends DataType>> PRIMARY_KEY_UNSUPPORTED_LOGICAL_TYPES =
  >             Arrays.asList(
  >                     MapType.class,
  >                     ArrayType.class,
  >                     RowType.class,
  >                     MultisetType.class,
  >                     VectorType.class,
  >                     VariantType.class,
  >                     GeometryType.class,
  >                     GeographyType.class);

  Against the seven types: boolean, float, double, bytes and timestamp are not on that list, so they may be key columns (Inferred from their absence, not run); a JSON-like variant may not. By default (`primary-key.nullable` off), a nullable key column is made required rather than refused; the code sets every key column to the option's nullability, in either direction:

  Source: https://github.com/apache/paimon/blob/release-2.1.1/paimon-api/src/main/java/org/apache/paimon/schema/Schema.java#L176-L190 (quoted as paimon-6)

  > // SQL engines may implicitly make primary key fields NOT NULL. Normalize them to the
  >         // nullability selected by the table option so all engines expose the same table schema.

  Since 2026 a table may opt in to nullable keys, compared with null-safe equality:

  Source: https://github.com/apache/paimon/blob/release-2.1.1/docs/docs/primary-key-table/index.md#L118-L135 (quoted as paimon-7)

  > Null key components use null-safe equality. For example, two records whose key is `(1, NULL)` are
  > treated as the same key and are merged by the configured merge engine. The option is disabled by
  > default and cannot be changed after the table has snapshots.

  The key is a list, and records in each file are sorted by key (`primary-key-table/index.md` L101-L104); whether the declared order of the key's columns sets the sort order was not confirmed from the source. An empty primary key makes an append table, not a primary-key table (`Schema.java` L161-L163). The lead given to the survey, that the key must include the partition keys, is wrong: it need not, at the cost of an index from key to partition or a complete changelog (`data-distribution.md` L151-L171).

- **Collisions with names the system adds.** Refused (paimon-1). The system writes `_KEY_`-prefixed copies of the key, `_SEQUENCE_NUMBER` and `_VALUE_KIND` beside the user's columns in each data file:

  Source: https://github.com/apache/paimon/blob/release-2.1.1/docs/docs/concepts/spec/datafile.md#L97-L101 (quoted as paimon-8)

  > | 2 | `_SEQUENCE_NUMBER` (BIGINT) | Orders record versions during merging. |

- **When the check runs.** When the schema is constructed and when a table is created or altered (`SchemaValidation.java` L172-L176). No switch turns the checks off.
- **Namespaces.** Two levels, a database and a table. There is a database named `default`, and `sys` is reserved:

  Source: https://github.com/apache/paimon/blob/release-2.1.1/paimon-core/src/main/java/org/apache/paimon/catalog/Catalog.java#L1338-L1345 (quoted as paimon-9, paimon-10)

  > String SYSTEM_DATABASE_NAME = "sys";

  > String DEFAULT_DATABASE = "default";

  How the default database is applied when none is named was not traced. A table's files are placed at `<warehouse>/<database>.db/<table>` (`CatalogUtils.java` L91-L93); whether that limits a name's characters was not checked.

**Stated why.**

- For refusing a variant key, at creation rather than at runtime, ArnavBalyan (MEMBER), the author of pull request 9105, approved by JingsongLi:

  Source: https://github.com/apache/paimon/pull/9105 (quoted as paimon-11)

  > - Variant has no comparator case in codegen, keys built with it fail at runtime. Ensure we can detect it similar to Map and array at table creation and fail the creation with variant key for safety.

- For setting key columns to one nullability, so that every engine shows the same schema, the source comment (paimon-6), added in pull request 9094. It does not say why the default is required: the pull request records only that Paimon "previously rewrote every primary-key field to `NOT NULL`" (paimon-12).
- For allowing nullable keys as an option, JingsongLi (CONTRIBUTOR on GitHub), the author of pull request 9094:

  Source: https://github.com/apache/paimon/pull/9094 (quoted as paimon-12)

  > Some upstream systems can produce null components in logical merge keys. Paimon previously rewrote every primary-key field to `NOT NULL`, preventing true primary-key tables from representing and consistently merging these records.

**No stated rationale found** for refusing the system names (as opposed to stating each field's purpose, paimon-8), for making key columns required by default, or for allowing floating-point keys. Looked in the documentation files named above, `catalog.md`, the history of `SchemaValidation.java` L141-L150 and L312-L326 (introduced by a code move, pull request 544) and of `Schema.java` L176-L192, and pull requests 9094 and 9105.

**Inferred why.** The system's own fields share each data file's rows with the user's columns (paimon-8), so a user column of the same name would collide in the file.

**Constraints behind the choice.** Storage sorted and merged by key, so a key's type needs a comparator (paimon-11). Columns carry field ids; the system fields have ids from a reserved range (from `Integer.MAX_VALUE / 2`) as well as reserved names (`SpecialFields.java` L74-L107, read and not run). Several engines (Flink, Spark, Python) read one table; SQL engines "may implicitly make primary key fields NOT NULL" (paimon-6), and pull request 9094 names Flink SQL, whose "primary-key constraints imply `NOT NULL`".

**Costs and dissent.** Nullable keys were impossible until pull request 9094, and the option rules out a streaming-read combination (`primary-key-table/index.md` L138-L144). Making a nullable column required changes what the user declared, silently.

### C8. Spark, Hudi, Arrow and Parquet (brief)

Read only for one theme each, at Spark `v4.3.0`, Hudi `release-1.2.1`, Arrow `apache-arrow-26.0.1` and Parquet format `apache-parquet-format-2.14.0`.

- **Spark: three outcomes for a collision, in one interface.** A data source may let Spark rename its metadata column; otherwise the user's column hides it, and refusing is recommended:

  Source: https://github.com/apache/spark/blob/v4.3.0/sql/catalyst/src/main/java/org/apache/spark/sql/connector/catalog/SupportsMetadataColumns.java#L55-L67 (quoted as spark-2)

  > * If false, the data column will hide the metadata column. It is recommended that Table
  >    * implementations which do not support renaming should reject data column names that conflict
  >    * with metadata column names.

  Why renaming was added, by Ryan Johnson, its reporter:

  Source: https://issues.apache.org/jira/browse/SPARK-42683 (quoted as spark-3)

  > Today, if a datasource already has a column called `_metadata`, queries cannot access the file-source metadata column that normally carries that name.

- **Hudi: one helper puts the system's field in place of the user's.** Hudi adds `_hoodie_*` metadata fields to every record. In `addMetadataFields`, a user field with one of those names is not carried over, and the system's field takes its place (`HoodieSchemaUtils.java` L124-L165, read and not run). Whether an earlier step refuses such a schema was not checked, and no stated rationale was looked for. The same skip also lets a schema that already carries the metadata fields pass through the helper again unchanged; which of the two it was written for is not stated (Inferred). Whether Hudi as a whole refuses, drops or replaces a user field of that name is therefore not established.
- **Arrow: any name.** A field's name is any UTF-8 string, and may be absent:

  Source: https://github.com/apache/arrow/blob/apache-arrow-26.0.1/format/Schema.fbs#L520-L522 (quoted as arrow-1)

  > /// Name is not required (e.g., in a List)

  Arrow reserves prefixes in metadata keys (`ARROW:`) and extension names (`arrow.`), not in field names (`Columnar.rst` L1679-L1704).
- **Parquet: any name.** The format's field name is a required string with no rule (parquet-1).

Only what is above was read for these four. **Stated why:** Spark's, spark-3; none was looked for in Hudi, Arrow or Parquet. **Inferred why:** none. **Constraints behind the choice** and **costs and dissent:** not examined, beyond Spark's removal of its own Parquet name check (C6). **Where looked:** Spark's `SupportsMetadataColumns.java` and `ParquetSchemaConverter.scala`, SPARK-27442 and SPARK-42683; Hudi's `HoodieRecord.java` and `HoodieSchemaUtils.java`; Arrow's `Schema.fbs` and `Columnar.rst`; Parquet's `parquet.thrift`.

---
## Databases and stores

### C9. PostgreSQL

**What it does.** Read at `REL_19_0` (no GitHub releases; the newest release tag on the read date): the documentation source under `doc/src/sgml/` and the server source. Quotations from the documentation keep its SGML markup.

- **Names.** An unquoted identifier starts with a letter, including letters with diacritical marks and non-Latin letters, or an underscore, and continues with letters, underscores, digits or `$` (`syntax.sgml` L116-L124, not quoted). A quoted identifier may hold any character except code zero (`syntax.sgml` L185-L189). Unquoted names are folded to lower case, and the documentation says this departs from the SQL standard:

  Source: https://github.com/postgres/postgres/blob/REL_19_0/doc/src/sgml/syntax.sgml#L193-L205 (quoted as pg-1, pg-2)

  > Quoting an identifier also makes it case-sensitive, whereas
  > unquoted names are always folded to lower case.

  > (The folding of
  > unquoted names to lower case in <productname>PostgreSQL</productname> is
  > incompatible with the SQL standard, which says that unquoted names
  > should be folded to upper case.

  How an unquoted name is folded depends on the database's encoding. `A` to `Z` are always folded. Any other character is folded by the locale's `tolower()` only when the encoding is single-byte, so in a multibyte encoding only ASCII letters are folded (`scansup.c` L53-L72, read from the code, not run).

  An identifier longer than 63 bytes is cut short, with a notice, not refused:

  Source: https://github.com/postgres/postgres/blob/REL_19_0/doc/src/sgml/syntax.sgml#L133-L140 (quoted as pg-3)

  > The system uses no more than <symbol>NAMEDATALEN</symbol>-1
  > bytes of an identifier; longer names can be written in
  > commands, but they will be truncated.

  Source: https://github.com/postgres/postgres/blob/REL_19_0/src/backend/parser/scansup.c#L84-L105 (quoted as pg-4)

  > errmsg("identifier \"%s\" will be truncated to \"%.*s\"",

  Two columns of one name are refused (`heap.c` L490-L503: "column name \"%s\" specified more than once"); the names are compared as already folded, so `"A"` and `a` are two columns (Inferred from the code). Schema names beginning `pg_` are refused (`ddl.sgml` L3537-L3538).

- **Keys.** A primary key makes its columns required, rather than refusing a nullable one:

  Source: https://github.com/postgres/postgres/blob/REL_19_0/doc/src/sgml/ddl.sgml#L1015-L1053 (quoted as pg-5)

  > Adding a primary key will automatically create a unique B-tree index
  > on the column or group of columns listed in the primary key, and will
  > force the column(s) to be marked <literal>NOT NULL</literal>.

  A primary key "requires that the values be both unique and not null" (`ddl.sgml` L1015-L1017): a second row with the same key is refused, not merged.

  A key column must be declared and may not repeat:

  Source: https://github.com/postgres/postgres/blob/REL_19_0/src/backend/parser/parse_utilcmd.c#L2751-L2773 (quoted as pg-6, pg-7)

  > errmsg("column \"%s\" named in key does not exist", key),

  > errmsg("column \"%s\" appears twice in primary key constraint",

  A key column's type needs a default B-tree operator class (`indexcmds.c` L2316-L2324). Against the seven types: `bool`, `bytea`, `float8`, `timestamptz` and `jsonb` have one, and `json` has none (`pg_opclass.dat` and `indexcmds.c`, read and not run); that a `json` column therefore cannot be a key is Inferred from the catalogue and the error, not run. `json` keeps an exact copy of its text, with its white space, key order and repeated keys; `jsonb` keeps none of them (`json.sgml` L46-L55, not quoted). The usual comparison operators are available for `jsonb` and not for `json` (`func-json.sgml` L85-L87, not quoted). A key's column order matters for how the index can be used, being most efficient on its leading columns (`indices.sgml` L456-L463); that it does not matter for uniqueness is Inferred. A table need not have a primary key (`ddl.sgml` L1056-L1074).

- **Collisions with names the system adds.** The system's own columns (`tableoid`, `xmin`, `cmin`, `xmax`, `cmax`, `ctid`) cannot be user column names, even quoted:

  Source: https://github.com/postgres/postgres/blob/REL_19_0/doc/src/sgml/ddl.sgml#L1449-L1460 (quoted as pg-8)

  > Every table has several <firstterm>system columns</firstterm> that are
  > implicitly defined by the system.  Therefore, these names cannot be
  > used as names of user-defined columns.

  Source: https://github.com/postgres/postgres/blob/REL_19_0/src/backend/catalog/heap.c#L470-L487 (quoted as pg-9)

  > errmsg("column name \"%s\" conflicts with a system column name",

  Views and composite types, which have no system columns, skip the check (the same lines).

- **When the check runs.** At `CREATE TABLE`, as an error that aborts the transaction:

  Source: https://github.com/postgres/postgres/blob/REL_19_0/src/backend/catalog/heap.c#L445-L452 (quoted as pg-10)

  > *		this is used to make certain the tuple descriptor contains a
  > *		valid set of attribute names and datatypes.  a problem simply
  > *		generates ereport(ERROR) which aborts the current transaction.

  No setting was found that turns these checks off. Truncation is the one check that only warns.

- **Namespaces.** A database holds schemas, which hold tables, and schemas do not nest. A table created without a schema goes to `public`:

  Source: https://github.com/postgres/postgres/blob/REL_19_0/doc/src/sgml/ddl.sgml#L3550-L3644 (quoted as pg-11)

  > By default such tables (and other objects) are
  >     automatically put into a schema named <quote>public</quote>.

  The default is the first existing schema on `search_path`, which can be changed.

**Stated why.**

- For treating NaN as equal to NaN and greater than every other value, so that floating-point values can be sorted and indexed, the documentation:

  Source: https://github.com/postgres/postgres/blob/REL_19_0/doc/src/sgml/datatype.sgml#L889-L897 (quoted as pg-12)

  > In order to allow floating-point values to be sorted and used
  > in tree-based indexes, <productname>PostgreSQL</productname> treats
  > <literal>NaN</literal> values as equal, and greater than all
  > non-<literal>NaN</literal> values.

- For refusing system column names: they are "implicitly defined by the system" (pg-8).
- For folding 7-bit characters by ASCII rules, and other characters by the locale's `tolower()` only in a single-byte encoding, a source comment:

  Source: https://github.com/postgres/postgres/blob/REL_19_0/src/backend/parser/scansup.c#L56-L62 (quoted as pg-13)

  > SQL99 specifies Unicode-aware case normalization, which we don't yet
  > * have the infrastructure for.  Instead we use tolower() to provide a
  > * locale-aware translation.  However, there are some locales where this
  > * is not right either (eg, Turkish may do strange things with 'i' and
  > * 'I').  Our current compromise is to use tolower() for characters with
  > * the high bit set, as long as they aren't part of a multi-byte
  > * character, and use an ASCII-only downcasing for 7-bit characters.

- For 63 bytes rather than 64, a source comment:

  Source: https://github.com/postgres/postgres/blob/REL_19_0/src/include/pg_config_manual.h#L32-L39 (quoted as pg-16)

  > Names actually are limited to one fewer byte than this,
  >  * because the length must include a trailing zero byte.
- For schemas, three reasons in one list:

  Source: https://github.com/postgres/postgres/blob/REL_19_0/doc/src/sgml/ddl.sgml#L3398-L3437 (quoted as pg-19, pg-20, pg-14)

  > To allow many users to use one database without interfering with
  >       each other.

  > To organize database objects into logical groups to make them
  >       more manageable.

  > Third-party applications can be put into separate schemas so
  >       they do not collide with the names of other objects.

- For the reserved `pg_` prefix on system tables:

  Source: https://github.com/postgres/postgres/blob/REL_19_0/doc/src/sgml/ddl.sgml#L3762-L3765 (quoted as pg-15)

  > System tables will continue to follow the convention of having
  > names beginning with <literal>pg_</literal>, so that they will not
  > conflict with unqualified user-table names so long as users avoid
  > the <literal>pg_</literal> prefix.

- For a default schema found on a search path, the documentation:

  Source: https://github.com/postgres/postgres/blob/REL_19_0/doc/src/sgml/ddl.sgml#L3582-L3583 (quoted as pg-17)

  > Qualified names are tedious to write, and it's often best not to
  >     wire a particular schema name into applications anyway.

**No stated rationale found** for folding to lower rather than upper case, or for cutting a long name short rather than refusing it. Looked in `syntax.sgml`, `ddl.sgml`, `ref/create_table.sgml`, `scansup.c`, `heap.c` and `pg_config_manual.h`. The pgsql-hackers archives were not searched.

**Inferred why.** The system columns are stored in each row (`xmin`, `xmax`, `ctid` serve its concurrency control and physical addressing), so a user column of the same name would make a reference ambiguous.

**Constraints behind the choice.** A server whose catalogue checks every declaration once, inside a transaction. Names are written in SQL text, where an unquoted name must be told apart from a key word, and quoting is the way out (`syntax.sgml` L107-L125, not quoted). Uniqueness enforced by a B-tree, so a key's type needs an order and an equality (pg-12).

**Costs and dissent.** The documentation itself calls the folding incompatible with the standard and advises always or never quoting a name (pg-2). Two long names sharing their first 63 bytes collide once cut short (Inferred). DuckDB calls PostgreSQL's case behaviour a problem for interoperation (C10, duck-3). The documentation names a cost of the search path:

Source: https://github.com/postgres/postgres/blob/REL_19_0/doc/src/sgml/ddl.sgml#L3594-L3597 (quoted as pg-18)

> The ability to create like-named objects in different schemas complicates
>     writing a query that references precisely the same objects every time.  It
>     also opens up the potential for users to change the behavior of other
>     users' queries, maliciously or accidentally.

### C10. DuckDB (a leaning)

The maintainer named DuckDB once as a possible storage engine (`CONTEXT.md`, "Leanings, not decisions"). It is cited here as that leaning, not as a decision.

**What it does.** Read at `v2.0.1`, and the documentation in `duckdb/duckdb-web` at commit `91d52bc` under `docs/2.0/` (`duckdb-web` has no tag for 2.0).

- **Names.** Quoted identifiers can use any keyword, whitespace or special character (`keywords_and_identifiers.md` L23, not quoted); whether an empty name or NUL is refused was not read. Identifiers are case-insensitive, quoted ones too, and keep the case they were written in:

  Source: https://github.com/duckdb/duckdb-web/blob/91d52bcb53d6d1c021bac96c358602335fdd5f61/docs/2.0/sql/dialect/keywords_and_identifiers.md#L86-L101 (quoted as duck-1, duck-2)

  > Identifiers in DuckDB are always case-insensitive, similarly to PostgreSQL.
  > However, unlike PostgreSQL (and some other major SQL implementations), DuckDB also treats quoted identifiers as case-insensitive.

  > While DuckDB treats identifiers in a case-insensitive manner, it preserves the cases of these identifiers.

  Case is compared in ASCII only ("`col_A` and `col_a` are equal but `col_á` is not equal to them", the same lines). Two columns that differ only in case are refused at `CREATE TABLE` (`column_list.cpp` L38-L51, "Column with name %s already exists!"; Inferred from the case-insensitive map it uses, not run). Duplicate names in a query's result are renamed instead (`name_1`, `name_2`).

- **Keys.** A primary key implies NOT NULL, and is enforced by an index:

  Source: https://github.com/duckdb/duckdb-web/blob/91d52bcb53d6d1c021bac96c358602335fdd5f61/docs/2.0/sql/constraints.md#L77-L82 (quoted as duck-4)

  > * A primary key constraint also enforces the keys to not be `NULL`.

  A key column must be declared, may not repeat and may not be generated (`bind_create_table.cpp` L192-L208). The index takes keys of some physical types only:

  Source: https://github.com/duckdb/duckdb/blob/v2.0.1/src/execution/index/art/art.cpp#L79-L99 (quoted as duck-5, duck-6)

  > // FIXME: Use the new byte representation function to support nested types.

  > throw InvalidTypeException(logical_types[i], "Invalid type for index key.");

  Against the seven types, by a chain Inferred from `art.cpp`, `types.cpp` and the JSON type's page, not run: boolean, integer, float and text are among the index's types; bytes and JSON are stored as text, and timestamp as a 64-bit integer, so all seven may be key columns, and nested types may not. No statement was found on whether key order matters. Because `JSON` is stored as text, two JSON values that differ only in whitespace or in the order of an object's keys are not equal (`json_type.md` L25-L65, not quoted).

- **Collisions with names the system adds.** A user column named `rowid` hides the `rowid` pseudocolumn, and is not refused:

  Source: https://github.com/duckdb/duckdb-web/blob/91d52bcb53d6d1c021bac96c358602335fdd5f61/docs/2.0/sql/statements/select.md#L147-L183 (quoted as duck-7)

  > > If there is a user-defined column named `rowid`, it shadows the `rowid` pseudocolumn.

- **When the check runs.** Duplicate columns are refused as each is added to the column list (`column_list.cpp` L18-L28 and L38-L51), and key columns are checked while `CREATE TABLE` is bound (`bind_create_table.cpp` L192-L208). That the key type is checked at `CREATE TABLE` too, when the index is built, is Inferred, not run. No switch turns the checks off; `preserve_identifier_case` changes how unquoted names are folded, not whether they are checked.
- **Namespaces.** A table lives in a database and a schema. One created without either goes to the default database and the schema `main`:

  Source: https://github.com/duckdb/duckdb-web/blob/91d52bcb53d6d1c021bac96c358602335fdd5f61/docs/2.0/sql/statements/attach.md#L349-L355 (quoted as duck-8)

  > When a table is created without any qualifications, the table is created in the default schema of the default database. The default database is the database that is launched when the system is created – and the default schema is `main`.

**Stated why.** For case-insensitive names that keep their case, the documentation:

Source: https://github.com/duckdb/duckdb-web/blob/91d52bcb53d6d1c021bac96c358602335fdd5f61/docs/2.0/sql/dialect/postgresql_compatibility.md#L99-L126 (quoted as duck-3)

> For DuckDB, this behavior was problematic when interfacing with other tools (e.g., Parquet, Pandas) that are case-sensitive by default – since all identifiers would be lowercased all the time.
> Therefore, DuckDB achieves case insensitivity by making identifiers fully case insensitive throughout the system but [_preserving their case_]({% link docs/2.0/sql/dialect/keywords_and_identifiers.md %}#rules-for-case-sensitivity).

For limiting key types, the FIXME says nested types are not supported yet (duck-5), not that they are ruled out.

**No stated rationale found** for letting a user column hide `rowid`, for the name `main`, or on key order. Looked in the documentation pages named above, `create_table.md`, `indexes.md`, and the source files `column_list.cpp`, `identifier.hpp`, `art.cpp`, `bind_create_table.cpp` and `types.cpp`. DuckDB's issues and pull requests were not searched, because GitHub's search limit was nearly spent.

**Inferred why.** None beyond the stated reasons.

**Constraints behind the choice.** An engine embedded in the host's process, used beside tools that compare names with case kept (duck-3). Primary keys enforced by an ART index, which is persisted on disk, must fit in memory while it is built (`indexes.md` L23-L33, not quoted), and takes keys of some physical types only (duck-5, duck-6). `rowid` is added to the table's names only when no column takes it (`column_list.cpp` L31-L35, read and not run). Names are written in SQL text, where an unquoted name must be told apart from a key word (Inferred).

**Costs and dissent.** Because of case folding, a Parquet column `a` cannot be selected when a column `A` comes before it (`sql_quirks.md` L92-L94), and when two joined tables spell one name in different cases, "one will be selected randomly" (`keywords_and_identifiers.md` L146-L148).

### C11. SQLite

**What it does.** Read from `sqlite.org` on the read date, when version 3.54.1 was current, and from the source mirror at `version-3.54.1`.

- **Names.** A `CREATE TABLE`, other than one `AS SELECT`, has one or more column definitions (`lang_createtable.html`, not quoted). Table names beginning `sqlite_` are refused:

  Source: https://www.sqlite.org/lang_createtable.html (quoted as sqlite-1)

  > Table names that begin with "sqlite_" are reserved for internal use. It
  >  is an error to attempt to create a table with a name that starts with
  >  "sqlite_".

  Column names are compared with case folded, after quotes are removed, so `"A"` and `a` clash as a duplicate (`build.c` L1605-L1614 and `select.c` L314-L333; Inferred from the code, not run).

- **Keys.** A primary key column may hold NULL in an ordinary table, against the standard. A `WITHOUT ROWID` or `STRICT` table accepts a key column declared without `NOT NULL`, and makes it required:

  Source: https://www.sqlite.org/lang_createtable.html (quoted as sqlite-2)

  > According to the SQL standard, PRIMARY KEY should always imply NOT NULL.
  >  Unfortunately, due to a bug in some early versions, this is not the
  >  case in SQLite.

  Source: https://www.sqlite.org/lang_createtable.html (quoted as sqlite-9)

  > Unless the column is an INTEGER PRIMARY KEY or
  >   the table is a WITHOUT ROWID table or a STRICT table
  >   or the column is declared NOT NULL,
  >   SQLite allows NULL values in a PRIMARY KEY column.

  Source: https://www.sqlite.org/stricttables.html (quoted as sqlite-10)

  > Columns that are part of the PRIMARY KEY are implicitly NOT NULL.
  > However, even though the PRIMARY KEY has an implicit NOT NULL constraint,
  > when a NULL value is inserted into an INTEGER PRIMARY KEY column, the
  > NULL is automatically converted into a unique integer, using the same
  > rules for INTEGER PRIMARY KEY on ordinary, non-strict tables.

  Source: https://www.sqlite.org/withoutrowid.html (quoted as sqlite-11, sqlite-12)

  > NOT NULL is enforced on every column of the PRIMARY KEY in a WITHOUT
  > ROWID table.

  > But WITHOUT ROWID
  > tables do follow the standard and will throw an error on any attempt to
  > insert a NULL into a PRIMARY KEY column.

  In an ordinary table, NULLs in a key are distinct from each other, so two rows whose keys hold NULL do not clash:

  Source: https://www.sqlite.org/lang_createtable.html (quoted as sqlite-8)

  > For the purposes of determining the uniqueness of primary key values, NULL values are considered distinct from all other values, including other NULLs.

  A primary key lists column names only. Whether a table must have one depends on its kind, which is declared apart from the key:

  Source: https://www.sqlite.org/lang_createtable.html (quoted as sqlite-13)

  > The PRIMARY KEY is optional for ordinary tables but is required for WITHOUT ROWID tables.

  No type restriction on key columns is stated; SQLite's columns are dynamically typed outside `STRICT` tables.

- **Collisions with names the system adds.** A user column named `rowid`, `oid` or `_rowid_` takes that name, and the row's integer id can no longer be reached by it:

  Source: https://www.sqlite.org/lang_createtable.html (quoted as sqlite-3)

  > If a table contains a user defined column named "rowid", "oid" or "_rowid_",
  > then that name always refers the explicitly declared column and cannot be used
  > to retrieve the integer rowid value.

- **When the check runs.** Names and duplicate columns are refused while `CREATE TABLE` is parsed. A NULL in a key and a repeated key are found when a row is inserted or updated. Whether NULL keys are refused is chosen per table, by its kind (`STRICT`, `WITHOUT ROWID`) or a `NOT NULL` on the column, not by a setting. A NULL written to an `INTEGER PRIMARY KEY` is not refused: it is replaced by a new unique integer, in an ordinary table and a `STRICT` one (sqlite-10). A `WITHOUT ROWID` table refuses it (sqlite-12).
- **Namespaces.** A table belongs to one database: `main`, `temp` or an attached one. Without a schema name it goes to `main`:

  Source: https://www.sqlite.org/lang_createtable.html (quoted as sqlite-4)

  > If no schema name is specified and the
  >  TEMP keyword is not present then the table is created in the main
  >  database.

**Stated why.** For keeping nullable keys, the documentation:

Source: https://www.sqlite.org/lang_createtable.html (quoted as sqlite-5)

> SQLite could be fixed to
>  conform to the standard, but doing so might break legacy applications.

Source: https://www.sqlite.org/quirks.html (quoted as sqlite-6, sqlite-15, sqlite-7)

> This is a bug, but by the time the problem was discovered there
> where so many databases in circulation that depended on the bug that
> the decision was made to support the buggy behavior moving forward.

> Though stable now, when SQLite was first designed, the rules for
>  unicode case folding were still in flux.  That means that the
>  behavior might have changed with each new unicode release, disrupting
>  applications and corrupting indexes in the process.

> The tables necessary to do full and proper unicode case folding are
>  larger than the whole SQLite library.

The last two are said of the SQL functions `upper()` and `lower()`; that the same reason applies to comparing names is Inferred.

For letting key words be used as names, the documentation:

Source: https://www.sqlite.org/quirks.html (quoted as sqlite-14)

> The ability to use keywords as identifiers promotes backwards compatibility.

**No stated rationale found** for reserving `sqlite_` beyond "internal use", or for letting a user column take `rowid`'s name rather than refusing it. Looked in `lang_createtable.html`, `lang_keywords.html`, `lang_naming.html`, `withoutrowid.html`, `stricttables.html`, `lang_attach.html`, `rowidtable.html` and `quirks.html`, and `build.c`, `select.c` and `util.c`.

**Inferred why.** None beyond the stated reasons.

**Constraints behind the choice.** A library embedded in the host's process, with a very large number of database files in existence; compatibility with them outweighs correcting a rule (sqlite-5, sqlite-6). The rowid is the key of the table's B-tree, reached by special names in place of a column name (`lang_createtable.html`, not quoted). Names are written in SQL text, where an unquoted name must be told apart from a key word (Inferred).

**Costs and dissent.** The project's own documentation calls nullable primary keys "a bug", and corrects them only in the newer kinds of table. Allowing key words as names has a cost the documentation shows with a table named `tableZ` (`quirks.html`, the section on keywords as identifiers, not quoted).

### C12. ClickHouse

**What it does.** Read at `v26.9.43.13-stable`: documentation under `docs/reference/` (the lead's `docs/en/` no longer exists at this tag) and the source.

- **Names.** An unquoted identifier matches `^[a-zA-Z_][0-9a-zA-Z_]*$` and is not a keyword; anything else is quoted (`syntax.mdx` L108-L126). Column names are compared exactly, with case kept (`ColumnsDescription.cpp` L429-L433 and L803-L806; Inferred from the code, as no documentation sentence was found saying so). Dots in a column name are discouraged, not refused, because they can be read as a nested structure (`syntax.mdx` L132-L138).
- **Keys.** The sorting key need not be unique, may be empty, and orders the data on disk:

  Source: https://github.com/ClickHouse/ClickHouse/blob/v26.9.43.13-stable/docs/reference/engines/table-engines/mergetree-family/mergetree.mdx#L157-L225 (quoted as ch-1, ch-2)

  > ClickHouse does not require a unique primary key. You can insert multiple rows with the same primary key.

  > You can create a table without a primary key using the `ORDER BY tuple()` syntax.

  Each part on disk is sorted by the key's columns in order:

  Source: https://github.com/ClickHouse/ClickHouse/blob/v26.9.43.13-stable/docs/reference/engines/table-engines/mergetree-family/mergetree.mdx#L161-L163 (quoted as ch-9)

  > When data is inserted in a table, separate data parts are created and each of them is lexicographically sorted by primary key.

  A nullable column is refused in the key unless a setting, off by default, allows it:

  Source: https://github.com/ClickHouse/ClickHouse/blob/v26.9.43.13-stable/docs/reference/engines/table-engines/mergetree-family/mergetree.mdx#L202 (quoted as ch-3)

  > You can use `Nullable`-typed expressions in the `PRIMARY KEY` and `ORDER BY` clauses but it is strongly discouraged.

  A repeated expression in the key is refused unless `allow_suspicious_indices` is set; the primary key must be a prefix of the sorting key (`MergeTreeData.cpp` L481-L492 and L1072-L1080). A floating-point partition key is refused by default (`allow_floating_point_partition_key`, default 0); no type restriction on the sorting key beyond nullable was found in the code read (`checkKeyExpression`, `checkProperties`), and whether a JSON column can be in it was not settled.

- **Collisions with names the system adds.** A user column with a virtual column's name hides the virtual column:

  Source: https://github.com/ClickHouse/ClickHouse/blob/v26.9.43.13-stable/docs/reference/engines/table-engines/index.mdx#L119-L127 (quoted as ch-4)

  > If you create a table with a column that has the same name as one of the table virtual columns, the virtual column becomes inaccessible. We do not recommend doing this. To help avoid conflicts, virtual column names are usually prefixed with an underscore.

- **When the check runs.** When a table is created. When an existing table is loaded, some checks are skipped and others run again. Among the checks read, the nullable-key check is off on load whatever the setting says:

  Source: https://github.com/ClickHouse/ClickHouse/blob/v26.9.43.13-stable/src/Storages/MergeTree/MergeTreeData.cpp#L836-L841 (quoted as ch-5)

  > bool sanity_checks = mode <= LoadingStrictnessLevel::CREATE;
  >     allow_nullable_key = !sanity_checks || (*settings)[MergeTreeSetting::allow_nullable_key];

  The repeated-expression check and a check that no key column uses a lossy codec are also skipped on load (`MergeTreeData.cpp` L1090-L1092 and L1097-L1128). Still checked on load: the primary key must be a prefix of the sorting key, and a key may not hold constants or array joins (L1078-L1080, L1130-L1142, L1032-L1059 and L1486; read from the code, not run). Two of the checks can be switched off per table (`allow_nullable_key`, `allow_suspicious_indices`).

- **Namespaces.** A table lives in a database, one level. The default database is `default`, set by the server setting `default_database` (`default.mdx` L15-L17).

**Stated why.**

- For refusing nullable keys, the maintainer, alexey-milovidov (MEMBER), in issue 5319:

  Source: https://github.com/ClickHouse/ClickHouse/issues/5319#issuecomment-493717328 (quoted as ch-6)

  > Hi! This is doable but multiple potential complications exist.

  Source: https://github.com/ClickHouse/ClickHouse/issues/5319#issuecomment-493717383 (quoted as ch-7)

  > As an example, we allowed to use Nullables for minmax secondary index, but some issues start to appear #5246

  The first comment goes on to name the code involved in comparing keys and analysing the index. Pull request 12433, by amosbird (COLLABORATOR), added the setting, off by default, with no reason given for the default.

- For skipping the lossy-codec check when a table is loaded, a source comment:

  Source: https://github.com/ClickHouse/ClickHouse/blob/v26.9.43.13-stable/src/Storages/MergeTree/MergeTreeData.cpp#L1094-L1096 (quoted as ch-8)

  > Not on attach, so a table stored by an earlier version stays loadable.

- For the underscore on virtual columns: "To help avoid conflicts" (ch-4).

**No stated rationale found** for case-sensitive names, for letting a user column hide a virtual one rather than refusing it, for the default of `allow_nullable_key` beyond issue 5319, or for skipping the nullable-key and repeated-expression checks when a table is loaded. Looked in the documentation pages named above, `create/table.mdx`, `create/database.mdx`, `data-types/nullable.mdx`, `MergeTreeData.cpp`, `ColumnsDescription.cpp`, issue 5319 and pull request 12433.

**Inferred why.** Skipping the nullable-key and repeated-expression checks on load may serve the end ch-8 states for the lossy-codec check: a table stored by an earlier version, or under looser settings, stays loadable. The code states this for the lossy-codec check only.

**Constraints behind the choice.** A column store whose key is a sort order over a sparse index, not a uniqueness constraint. Names are written in SQL text, where an unquoted name must be told apart from a key word, and quoting is the way out (`syntax.mdx` L108-L126). Nullable values kept in a separate mask file. Virtual columns are not declared, are read-only, and are returned only when named: `SELECT *` leaves them out (`index.mdx` L121-L125, not quoted).

**Costs and dissent.** The documentation contradicts itself: "A `Nullable` type field can't be included in table indexes" (`nullable.mdx` L18) against ch-3. A virtual column hidden by a user column becomes unreachable, which the documentation only does "not recommend" (ch-4).

### C13. Google BigQuery

**What it does.** A hosted service with no published source; read from its documentation on `cloud.google.com` on the read date.

- **Names.** Column names have a character set, a length limit and reserved prefixes:

  Source: https://cloud.google.com/bigquery/docs/schemas (quoted as bq-1, bq-2, bq-3)

  > A column name can contain letters (a-z, A-Z), numbers (0-9), or underscores
  > (_), and it must start with a letter or underscore.

  > Column names have a maximum length of 300 characters.

  > Duplicate column names are not allowed even if the case differs.

  The reserved prefixes are `_TABLE_`, `_FILE_`, `_PARTITION`, `_ROW_TIMESTAMP`, `__ROOT__`, `_COLIDENTIFIER`, `_CHANGE_SEQUENCE_NUMBER`, `_CHANGE_TYPE` and `_CHANGE_TIMESTAMP` (the same page): three more than the lead given to the survey. "Flexible column names" widen the character set. Column names are compared with case folded, and dataset and table names with case kept unless a dataset is made case-insensitive (`reference/standard-sql/lexical`). In a qualified reference, repeated dots between the project, dataset and table are removed silently (`docs/tables`); a table name itself admits no dot (Inferred from its character categories). Table names follow other rules than column names: up to 1,024 UTF-8 bytes, of Unicode letters, marks, numbers, connectors (the underscore among them), dashes and spaces (`docs/tables`, not quoted).

- **Keys.** A primary key is declared `NOT ENFORCED`, and its columns must be of listed types:

  Source: https://cloud.google.com/bigquery/docs/primary-foreign-keys (quoted as bq-4, bq-5)

  > Primary keys and foreign keys must be of one of the following types:
  > BIGNUMERIC, BOOLEAN, BYTES, DATE, DATETIME, INT64, NUMERIC,
  > STRING, or TIMESTAMP.

  > Caution: Key constraints aren't enforced in BigQuery. You are
  > responsible for maintaining the constraints at all times. Queries over
  > tables with violated constraints might return incorrect results.

  Against the seven types: boolean, integer, text, bytes and timestamp are allowed; float and JSON are not. A key has at most 16 top-level columns.

- **Collisions with names the system adds.** The reserved prefixes are refused (above). The `_field_` prefix is renamed in a query's output instead:

  Source: https://cloud.google.com/bigquery/docs/schemas (quoted as bq-6)

  > Avoid using _field_ as a column name prefix. System-reserved prefixes
  > cause automatic renaming during queries.

- **When the check runs.** That names and key types are refused when a table is created is Inferred from the pages; no error text was found. A key's data is never checked (bq-5).
- **Namespaces.** Every table is in one dataset. There is no default dataset, but a query request may name one for unqualified tables:

  Source: https://cloud.google.com/bigquery/docs/reference/rest/v2/jobs/query (quoted as bq-7)

  > If not set, all table names in the query string must be qualified in the format 'datasetId.tableId'.

**Stated why.** For declaring keys at all, though they are not enforced:

Source: https://cloud.google.com/bigquery/docs/primary-foreign-keys (quoted as bq-8)

> BigQuery can use that information to eliminate or optimize
> certain query joins.

No other reason was found.

**No stated rationale found** for the reserved prefixes, the 300-character limit, excluding FLOAT64 and JSON from keys, or comparing column names with case folded. Looked in `docs/schemas`, `docs/datasets`, `docs/tables`, `docs/primary-foreign-keys`, `reference/standard-sql/lexical`, `reference/standard-sql/data-definition-language` and `reference/rest/v2/jobs/query`. BigQuery has no public design documents or source.

**Inferred why.** The reserved prefixes name the pseudo-columns the service exposes (`_PARTITION…`, `_FILE_…`, `_TABLE_…`, `_CHANGE_…`). Inferred from the names.

**Constraints behind the choice.** A hosted warehouse, where a key is declared but not enforced and is a hint to the optimiser (bq-5, bq-8). Names are written in SQL text, where an unquoted name must be told apart from a key word (Inferred).

**Costs and dissent.** Queries over data that breaks an unenforced key "might return incorrect results" (bq-5). Column names fold case while dataset and table names do not. A table named like one of its columns makes that column read as a STRUCT of the row (`docs/schemas`, not quoted).

### C14. Elasticsearch (brief)

Read at `v9.5.7`, for names and collisions only.

- **Names.** A field name may not be empty or only dots, and, for an index created on or after 8.6.0, not only whitespace. A dotted name is split into nested objects, not refused (`ObjectMapper.java` L746-L787).
- **Collisions with names the system adds.** Every document has metadata fields such as `_index` and `_id`. A document that carries one in its body is refused when it is written:

  Source: https://github.com/elastic/elasticsearch/blob/v9.5.7/server/src/main/java/org/elasticsearch/index/mapper/MetadataFieldMapper.java#L242-L248 (quoted as es-1)

  > "Field [" + fullPath() + "] is a metadata field and cannot be added inside a document. Use the index API request parameters."

  That a mapping declaring a field of that name is refused as "defined more than once" is Inferred from `MappingLookup.java` L96-L99 and L204-L206, not run.

**Stated why.** For the whitespace rule being tied to a version, a source comment: "blank field names were previously accepted in mappings, but not in documents" (`ObjectMapper.java`).

**No stated rationale found** for refusing metadata fields in a document. Looked in `ObjectMapper.java`, `MappingLookup.java`, `MetadataFieldMapper.java`, `DocumentParser.java`, `MapperService.java` and `document-metadata-fields.md`; no issue or pull request was read. Keys and namespaces were not examined.

**Inferred why.** Metadata fields such as the index and id are set by the request, so a document that set them could override how it is addressed.

**Constraints behind the choice.** A document store whose documents are addressed by request parameters.

**Costs and dissent.** The gate at 8.6.0 records an earlier inconsistency: blank names were accepted in mappings and refused in documents.

---
## Research 15's incidental evidence, checked again

Research 15 recorded, under "Open question 20: what makes a declaration valid", evidence it had not surveyed for its why. Each item is checked here against the sections above.

| Research 15's claim | Result | Where |
| --- | --- | --- |
| An identical redeclaration is handled in several ways by five comparables | **Not checked again.** It is outside the four themes this ticket names, and no survey here read it. | research 15, C1, C4, C23, C25 |
| OpenTelemetry's instrument names are case-insensitive, and the first-seen casing is returned | **Confirmed** at the same version (`v1.63.0`). New: no stated why for the case rule was found, and a maintainer thought its absence from the data model an oversight (otel-26); the SIG's decision and its principles were found (otel-21; that the principles are its reason is Inferred), and a maintainer's reason for first-seen over lowercasing or two streams (otel-22); the Python SDK lowercases instead. | C2 |
| client_python checks the names a metric "produces and clashes with", suffixes included | **Confirmed** at the same version (`v0.26.0`), at registration. New: client_golang checks fewer suffixes, only `_count`, `_sum` and `_bucket` beside a summary or a histogram, and only when metrics are gathered (prom-13). | C1 |
| Protocol Buffers' `reserved` names are refused at compile time, with one exception at parse time | **Confirmed** (pb-3). New: the reserved field-number range moved from the runtime to the compiler in 2023, with a stated why (pb-8). | C4 |
| Iceberg: float, double and optional fields cannot be identifier fields; the sentence gives a reason for the optional ones only | **Confirmed**, and the sentence indeed gives none for float and double. A reason exists elsewhere: the author of the pull request that added the rule gave one in review, NaN and -0 and being conservative (ice-10). | C5 |

## Comparables that chose otherwise

For each theme, the choices the comparables made, side by side. A comparable is named under each choice it made; where its authors gave a reason, the label is given. A qualifier carried from a comparable's section ("Inferred", "read from the code, not run") is carried here too.

### Names

- **Character set.**
  - A grammar of ASCII letters, digits and underscores, or close to it: Avro's specification (avro-1), Protocol Buffers (pb-1), OpenTelemetry's instrument names (otel-2), BigQuery's column names (bq-1), ClickHouse's unquoted identifiers.
  - Letters of any script, digits, underscores and `$`: PostgreSQL's unquoted identifiers.
  - Letters, marks, numbers, connectors, dashes and spaces of any script: BigQuery's table names.
  - Any string, or any UTF-8: Prometheus since 3.0 (prom-1; why, prom-21), OpenTelemetry's attribute keys (otel-4), Iceberg (no rule in its specification, C5), Arrow and Parquet, and quoted identifiers in PostgreSQL (any character but code zero), DuckDB (any key word, whitespace or special character) and ClickHouse.
  - Wider by an option: BigQuery's flexible column names (C13).
  - A list of refused characters: Delta, unless column mapping is on (delta-1; why, delta-6, disputed under C6).
  - Wider than its own specification: Avro's Java default (avro-3; why the specification stayed narrow, avro-9).
- **Case.**
  - Compared with case kept: Prometheus (prom-4), Avro (avro-2), OpenTelemetry's attribute keys (otel-4), Paimon's schemas (read from the code, not run; a catalog's comparison is its `case-sensitive` option), ClickHouse (Inferred), PostgreSQL's quoted names.
  - Compared with case folded, the spelling kept: OpenTelemetry's instrument names, the first spelling seen (otel-2, otel-3; why first-seen, otel-22; otel-21, Inferred), DuckDB, the written spelling (duck-1, duck-2; why, duck-3).
  - Compared with case folded, whether the spelling is kept not read: BigQuery's column names (bq-3), Delta (read from the code, not run), SQLite (Inferred; why `upper()` and `lower()` do not fold all of Unicode, sqlite-15, sqlite-7, a reason that its applying to names is Inferred).
  - Folded to one case on input: PostgreSQL's unquoted names (pg-1; why ASCII rules for 7-bit characters, pg-13), the OpenTelemetry Python SDK.
  - Left to the reader: Iceberg, where a clash by case shows only at a case-insensitive lookup.
  - Different rules for different names in one system: BigQuery (columns folded, datasets and tables not, unless a dataset is made case-insensitive); OpenTelemetry (instrument names folded, otel-2; attribute keys kept, otel-4).
- **Length.** A limit whose breach is an error, with the instrument returned or not as the SDK chooses: OpenTelemetry at 255 (otel-2, otel-13; why the limit was raised, otel-23). A stated maximum, the outcome above it not read: BigQuery's column names at 300 characters (bq-2) and table names at 1,024 UTF-8 bytes. Cut short with a notice: PostgreSQL at 63 bytes (pg-3, pg-4). No limit in the model: Prometheus.
- **Reserved words.** A primitive's name may not name a type: Avro (`Schema.java` L814-L815). A key word must be quoted: PostgreSQL (`syntax.sgml` L107-L125), DuckDB (`keywords_and_identifiers.md` L20), ClickHouse (`syntax.mdx` L108-L126). Many key words may be used unquoted where the parse allows: SQLite (why, sqlite-14).
- **A name rewritten rather than refused.** A name invalid for its consumer: Prometheus for consumers without UTF-8 (collisions it makes left undefined, prom-23; why, prom-29, prom-30), OpenTelemetry's export to Prometheus, Iceberg's names in Avro files (ice-2). A valid name normalised: client_python's counter suffix `_total`, removed to be added again on exposition (prom-6). A dotted field name read as a path of nested objects: Elasticsearch, when `subobjects` is on (`ObjectMapper.java` L744-L760).

### Keys

- **Floating point.** May be a key: PostgreSQL (how NaN is ordered so that it can be, pg-12), Paimon (Inferred from its deny-list), DuckDB (Inferred), ClickHouse's sorting key (no type restriction found in the code read), OpenTelemetry's attribute values (Inferred). May not: Iceberg (why, ice-10), BigQuery (no why found), Protocol Buffers' map keys (no why found), ClickHouse's partition key by default (no why found).
- **JSON-like values.** May not be a key: Iceberg (not primitive; read from the code, not run), Paimon's variant (why, paimon-11), Delta's partition columns (why, delta-2), BigQuery's JSON, PostgreSQL's `json` (Inferred). May: PostgreSQL's `jsonb` (read from the code, not run), DuckDB (Inferred; compared as text, so whitespace and key order count), OpenTelemetry's map values (Inferred).
- **Boolean.** Allowed by every comparable that lists key types: Iceberg (read from the code, not run; questioned and kept, ice-13), BigQuery, Protocol Buffers' map keys, PostgreSQL (read from the code, not run), Paimon (Inferred), DuckDB (Inferred), OpenTelemetry's attribute values (Inferred).
- **Bytes.** Allowed by Iceberg (read from the code, not run), BigQuery, PostgreSQL (read from the code, not run), Paimon (Inferred), DuckDB (Inferred) and OpenTelemetry's attribute values (Inferred); refused for Protocol Buffers' map keys (no why found).
- **No type restriction stated.** SQLite, whose columns are dynamically typed outside `STRICT` tables (C11).
- **Optional columns.** Refused: Iceberg (why, ice-11, ice-12), ClickHouse by default (why, ch-6, ch-7). Made required: PostgreSQL (pg-5), DuckDB (duck-4), Paimon by default (paimon-6), SQLite's `WITHOUT ROWID` and `STRICT` tables (sqlite-9, sqlite-10, sqlite-11). Allowed: SQLite's ordinary tables, where NULLs in a key are distinct from each other (sqlite-8; why, sqlite-5, sqlite-6), Paimon by an option, where they are equal (paimon-7; why, paimon-12), ClickHouse by a setting. A NULL replaced by a new value: SQLite's `INTEGER PRIMARY KEY`, outside `WITHOUT ROWID` tables (sqlite-10). Defined as not NULL but never checked: BigQuery ("unique for each row and not NULL", `primary-foreign-keys`; bq-5); whether a nullable column may be declared in a key was not found.
- **Declared, not repeated.** A key column must be declared: PostgreSQL (pg-6), DuckDB, Paimon (paimon-4), Iceberg (`Schema.java` L165-L168). A column may not repeat: PostgreSQL (pg-7), DuckDB, Paimon (paimon-3), client_golang for label names (prom-7), ClickHouse unless switched off, and Iceberg by holding a set. Not refused: client_python's label names (read, not run).
- **No key.** Of the comparables read, only SQLite declares a kind of table apart from its key: a `WITHOUT ROWID` table must have one (sqlite-13). In the others, an empty key means a table without one (the mapping is the researcher's): Iceberg (no identifier fields), ClickHouse (ch-2), Paimon (an append table, not a primary-key table), and PostgreSQL, which needs no primary key.
- **Order.** A set, order not kept: Iceberg's identifier fields, and the label or attribute sets of Prometheus (prom-8) and OpenTelemetry (otel-5). A list whose order sets the sort order on disk or the use of an index: ClickHouse (ch-9), PostgreSQL (for the index's use, not uniqueness, Inferred), Paimon (sorted by key; whether the declared order sets it was not confirmed).
- **Uniqueness enforced.** Enforced by refusing a second row: PostgreSQL (pg-5), DuckDB, SQLite. Enforced by merging the rows of one key: Paimon. Not enforced: Iceberg (ice-4), ClickHouse (ch-1), BigQuery (bq-5).

### Collisions with names the system adds

- **Refused.** PostgreSQL's system columns (pg-8, pg-9) and `pg_` schema names (`ddl.sgml` L3537-L3538; why, for system tables, pg-15), Paimon's system fields (paimon-1), Delta's Change Data Feed columns (delta-3), the Prometheus clients' `le`, `quantile` and `__` (prom-9, prom-10, prom-2), client_python's derived suffixes (prom-11), BigQuery's prefixes, SQLite's `sqlite_` tables (sqlite-1), Protocol Buffers' reserved field numbers (pb-5), Elasticsearch's metadata fields in a document (es-1).
- **The user's column hides the system's.** SQLite's `rowid` (sqlite-3), DuckDB's `rowid` (duck-7), ClickHouse's virtual columns (ch-4), Spark's metadata columns by default (spark-2), and so Iceberg's tables in Spark (Inferred).
- **One side is renamed.** The scraped label, by the Prometheus server (prom-14), unless `honor_labels` keeps it (prom-15). The system's column, by Spark when a source opts in (why, spark-3), and by Delta's row tracking, which picks a free name (delta-4). BigQuery's `_field_` in a query's output (bq-6).
- **Merged or left out.** OpenTelemetry's specification merges clashing labels with `;` (otel-9) and drops clashing scope attributes (otel-10); its Go and Collector exporters drop clashing scope attributes too (read, not run), but neither merges nor drops a data-point attribute that becomes an added label's name, and the Collector's does not merge data-point attributes that clash by rewriting (C2; Inferred). Hudi's `addMetadataFields` helper leaves out a user field named like one of its metadata fields (C8); whether an earlier step refuses such a schema was not checked.
- **Reserved, refusal not traced.** Paimon's `sys` database (paimon-9).
- **Not checked.** Iceberg's core, which reserves ids and not names (ice-6). OpenTelemetry's `otel.` prefix, reserved but not enforced in the code read. OpenTelemetry's scope, kept apart from a point's attributes until export (otel-10).

### When the check runs

- **At declaration.** PostgreSQL (pg-10), DuckDB, Paimon (why, paimon-11), Iceberg's identifier rules (ice-7), Avro at parse (why, avro-13), Protocol Buffers at compile, client_python and the OpenTelemetry Python SDK at construction (otel-15), the OpenTelemetry Go SDK at construction, reported beside a working instrument (otel-14), Delta on any change to a table's metadata, ClickHouse at creation, with some key checks run again on load (C12; others skipped, ch-5), SQLite for names, Elasticsearch's mapping for a field named like a metadata field (Inferred, C14).
- **Reported at registration.** client_golang at `Register` (prom-16). The OpenTelemetry specification forbids failing the application after initialisation (otel-19, otel-20).
- **At first use.** client_golang's `le` check for a `HistogramVec`, Iceberg's clash by case.
- **At each write, for the data.** SQLite's NULL key and duplicate key, when a row is inserted or updated; PostgreSQL's (pg-5) and DuckDB's (duck-4) duplicate or NULL key.
- **Downstream.** The Prometheus server at scrape (prom-18), client_golang's suffix check at gather (prom-13), OpenTelemetry's exporters (C2), Elasticsearch's metadata fields when a document is written (es-1).
- **Never, for the data.** BigQuery's keys (bq-5), Iceberg's identifier fields (ice-4). ClickHouse does not promise uniqueness at all (ch-1).
- **Can be switched off.** Avro's validator, and its validation of a data file's schema on read (avro-5, avro-6; why, avro-10, avro-11). ClickHouse's nullable-key and repeated-expression checks, per table; on load, both of them and the lossy-codec check (ch-5; why, for the lossy-codec check only, ch-8). Delta's partition-column check. Prometheus's old character set, per scrape configuration or by environment variable. Protocol Buffers' JSON-name check, for a descriptor pool (why, pb-9), and its naming style, per file or element (`enforce_naming_style`, pb-11). OpenTelemetry's Rust SDK name check, by a Cargo feature, for the whole build (otel-30; why, otel-31, otel-33, otel-32; opposed, otel-34). Not switchable: PostgreSQL, DuckDB, Paimon, Iceberg's identifier rules.
- **Moved, with a reason.** Protocol Buffers moved its reserved-number check from the runtime to the compiler (pb-8). Paimon moved a variant key's failure from runtime to creation (paimon-11). Iceberg moved its identifier checks into the schema's constructor (pull request 2943, no reason quoted).

### Namespaces (open question 10)

- **Every table in exactly one, with a named default when none is given.** PostgreSQL's `public` (pg-11; why a search path, pg-17; its cost, pg-18), DuckDB's `main` (duck-8), SQLite's `main` (sqlite-4), ClickHouse's `default`, Paimon's `default` (how it is applied was not traced).
- **Optional, with an empty or absent namespace when none is given.** Avro's enclosing or null namespace (avro-7, avro-8); Protocol Buffers' files without a package (pb-6; why a package is recommended, pb-7); Iceberg, whose identifier always carries a namespace that may be empty (ice-9).
- **Every table in exactly one, which must be named.** BigQuery's dataset, unless a query request names a default (bq-7). OpenTelemetry's meter, whose name is required, though an empty one is tolerated and gets no default (otel-16; why a meter is a namespace, otel-18).
- **None.** Prometheus, where a namespace is a prefix joined into the name (prom-19, prom-20). Delta's protocol, where a table is a directory and namespaces are the catalog's (delta-5).
- **Levels.** One within a database: PostgreSQL's schema (why, pg-14). Two: DuckDB's database and schema (duck-8); BigQuery's project and dataset (`docs/tables`). One: ClickHouse's database, SQLite's database, Paimon's database. Any number: Iceberg (ice-8), Avro, Protocol Buffers. One flat string, dotted by convention: OpenTelemetry's scope.
- **An empty namespace as a valid value.** Iceberg's Java API (ice-8, ice-9) and Avro's null namespace (avro-8).

## Candidates not examined, or dropped

- **Not examined, for lack of time:** InfluxDB, Kafka and DynamoDB among the stores; Micrometer, StatsD and DogStatsD, the Rust `metrics` crate and the OpenMetrics specification among the telemetry libraries; JSON Schema.
- **Examined in part:** Elasticsearch (keys and namespaces not examined); Hudi (record keys not examined, and whether an earlier step refuses a user field named like a metadata field); Spark, Arrow and Parquet (one theme each); catalog naming rules for Delta (Unity Catalog, Hive) and Iceberg (Hive, Glue); the empty key in PostgreSQL, DuckDB, SQLite and BigQuery; a table with no columns, outside Delta Kernel (C6) and SQLite (C11); empty names beyond Iceberg's table name and namespace (ice-8, ice-9; a lookup by an empty column name is refused, `Schema.java` L346), Prometheus's and OpenTelemetry's names and Elasticsearch's field names; path-based limits on names in directory-backed formats (Delta, Paimon); BigQuery's dataset names; how Paimon, DuckDB and ClickHouse compare NaN and -0 in a key; ClickHouse's `ReplacingMergeTree` and `CoalescingMergeTree`, which keep one row per sorting key when parts merge.
- **Sources not fetched:** the Avro mailing-list thread linked from AVRO-3680; the Iceberg mailing-list design thread on row identifiers; the pgsql-hackers archives on case folding and truncation; DuckDB's issues and pull requests on case.
- **Limited by GitHub's search rate limit,** shared by the survey agents and nearly spent before the survey began: the surveys traced reasons through commit history and blame instead, and did not search issues by keyword.
- **Not checked again:** research 15's evidence on an identical redeclaration (above).
- **Left to another ticket:** whether a declaration may be refused during a run (ticket 23).


## Files cited by path

The text cites some files by name and line range, without a source line of their own. Each was fetched at the pin below, and each cited range was read against the claim it supports. They are listed by the comparable that cites them. Files named only where the text lists where it looked are not repeated here.

- **C1.**
  - `0028-utf8.md`: https://github.com/prometheus/proposals/blob/5702051f059224f22a96f3c3a12cd7f05d7b08d3/proposals/0028-utf8.md
  - `0030-utf8-migration.md`: https://github.com/prometheus/proposals/blob/5702051f059224f22a96f3c3a12cd7f05d7b08d3/proposals/0030-utf8-migration.md
  - `configuration.md`: https://github.com/prometheus/prometheus/blob/v3.16.0/docs/configuration/configuration.md
  - `data_model.md`: https://github.com/prometheus/docs/blob/9124693ff7c4fbd447c53af355dfd7c224a8f7c0/docs/concepts/data_model.md
  - `desc.go`: https://github.com/prometheus/client_golang/blob/v1.25.0/prometheus/desc.go
  - `escaping_schemes.md`: https://github.com/prometheus/docs/blob/9124693ff7c4fbd447c53af355dfd7c224a8f7c0/docs/instrumenting/escaping_schemes.md
  - `histogram.go`: https://github.com/prometheus/client_golang/blob/v1.25.0/prometheus/histogram.go
  - `labels.go`: https://github.com/prometheus/client_golang/blob/v1.25.0/prometheus/labels.go
  - `metric.go`: https://github.com/prometheus/common/blob/v0.74.0/model/metric.go
  - `metrics.py`: https://github.com/prometheus/client_python/blob/v0.26.0/prometheus_client/metrics.py
  - `naming.md`: https://github.com/prometheus/docs/blob/9124693ff7c4fbd447c53af355dfd7c224a8f7c0/docs/practices/naming.md
  - `registry.go`: https://github.com/prometheus/client_golang/blob/v1.25.0/prometheus/registry.go
  - `registry.py`: https://github.com/prometheus/client_python/blob/v0.26.0/prometheus_client/registry.py
  - `scrape.go`: https://github.com/prometheus/prometheus/blob/v3.16.0/scrape/scrape.go
  - `validation.py`: https://github.com/prometheus/client_python/blob/v0.26.0/prometheus_client/validation.py
  - `writing_clientlibs.md`: https://github.com/prometheus/docs/blob/9124693ff7c4fbd447c53af355dfd7c224a8f7c0/docs/instrumenting/writing_clientlibs.md
- **C2.**
  - `Cargo.toml`: https://github.com/open-telemetry/opentelemetry-rust/blob/opentelemetry_sdk-0.33.1/opentelemetry-sdk/Cargo.toml
  - `_internal/__init__.py`: https://github.com/open-telemetry/opentelemetry-python/blob/v1.45.3/opentelemetry-sdk/src/opentelemetry/sdk/metrics/_internal/__init__.py
  - `api.md`: https://github.com/open-telemetry/opentelemetry-specification/blob/v1.63.0/specification/metrics/api.md
  - `collector.go`: https://github.com/open-telemetry/opentelemetry-collector-contrib/blob/v0.166.0/exporter/prometheusexporter/collector.go
  - `compatibility/prometheus_and_openmetrics.md`: https://github.com/open-telemetry/opentelemetry-specification/blob/v1.63.0/specification/compatibility/prometheus_and_openmetrics.md
  - `error-handling.md`: https://github.com/open-telemetry/opentelemetry-specification/blob/v1.63.0/specification/error-handling.md
  - `exporter.go`: https://github.com/open-telemetry/opentelemetry-go/blob/exporters/prometheus/v0.69.0/exporters/prometheus/exporter.go
  - `instrument.py`: https://github.com/open-telemetry/opentelemetry-python/blob/v1.45.3/opentelemetry-sdk/src/opentelemetry/sdk/metrics/_internal/instrument.py
  - `naming.md`: https://github.com/open-telemetry/semantic-conventions/blob/v1.45.0/docs/general/naming.md
  - `oteps/0016-named-tracers.md`: https://github.com/open-telemetry/opentelemetry-specification/blob/v1.63.0/oteps/0016-named-tracers.md
  - `provider.go`: https://github.com/open-telemetry/opentelemetry-go/blob/v1.47.0/sdk/metric/provider.go
  - `sdk.md`: https://github.com/open-telemetry/opentelemetry-specification/blob/v1.63.0/specification/metrics/sdk.md
- **C3.**
  - `NameValidator.java`: https://github.com/apache/avro/blob/release-1.12.2/lang/java/avro/src/main/java/org/apache/avro/NameValidator.java
  - `Schema.java`: https://github.com/apache/avro/blob/release-1.12.2/lang/java/avro/src/main/java/org/apache/avro/Schema.java
  - `_index.md`: https://github.com/apache/avro/blob/release-1.12.2/doc/content/en/docs/%2B%2Bversion%2B%2B/Specification/_index.md
- **C4.**
  - `descriptor.cc`: https://github.com/protocolbuffers/protobuf/blob/v36.2/src/google/protobuf/descriptor.cc
  - `edition-2024-spec.md`: https://github.com/protocolbuffers/protocolbuffers.github.io/blob/7712b0c36f911534ef07b755900aa142efc39b9f/content/reference/protobuf/edition-2024-spec.md
  - `editions.md`: https://github.com/protocolbuffers/protocolbuffers.github.io/blob/7712b0c36f911534ef07b755900aa142efc39b9f/content/programming-guides/editions.md
  - `json.md`: https://github.com/protocolbuffers/protocolbuffers.github.io/blob/7712b0c36f911534ef07b755900aa142efc39b9f/content/programming-guides/json.md
  - `style.md`: https://github.com/protocolbuffers/protocolbuffers.github.io/blob/7712b0c36f911534ef07b755900aa142efc39b9f/content/programming-guides/style.md
- **C5.**
  - `BaseSparkTable.java`: https://github.com/apache/iceberg/blob/apache-iceberg-1.12.0/spark/v4.2/spark/src/main/java/org/apache/iceberg/spark/source/BaseSparkTable.java
  - `IndexByName.java`: https://github.com/apache/iceberg/blob/apache-iceberg-1.12.0/api/src/main/java/org/apache/iceberg/types/IndexByName.java
  - `MetadataColumns.java`: https://github.com/apache/iceberg/blob/apache-iceberg-1.12.0/core/src/main/java/org/apache/iceberg/MetadataColumns.java
  - `Namespace.java`: https://github.com/apache/iceberg/blob/apache-iceberg-1.12.0/api/src/main/java/org/apache/iceberg/catalog/Namespace.java
  - `Schema.java`: https://github.com/apache/iceberg/blob/apache-iceberg-1.12.0/api/src/main/java/org/apache/iceberg/Schema.java
  - `SchemaUpdate.java`: https://github.com/apache/iceberg/blob/apache-iceberg-1.12.0/core/src/main/java/org/apache/iceberg/SchemaUpdate.java
  - `TableMetadata.java`: https://github.com/apache/iceberg/blob/apache-iceberg-1.12.0/core/src/main/java/org/apache/iceberg/TableMetadata.java
  - `TypeUtil.java`: https://github.com/apache/iceberg/blob/apache-iceberg-1.12.0/api/src/main/java/org/apache/iceberg/types/TypeUtil.java
  - `format/spec.md`: https://github.com/apache/iceberg/blob/apache-iceberg-1.12.0/format/spec.md
  - `rest-catalog-open-api.yaml`: https://github.com/apache/iceberg/blob/apache-iceberg-1.12.0/open-api/rest-catalog-open-api.yaml
- **C6.**
  - `CDCReader.scala`: https://github.com/delta-io/delta/blob/v4.4.1/spark/src/main/scala/org/apache/spark/sql/delta/commands/cdc/CDCReader.scala
  - `CDCReaderBase.scala`: https://github.com/delta-io/delta/blob/v4.4.1/spark/src/main/scala/org/apache/spark/sql/delta/commands/cdc/CDCReaderBase.scala
  - `OptimisticTransaction.scala`: https://github.com/delta-io/delta/blob/v4.4.1/spark/src/main/scala/org/apache/spark/sql/delta/OptimisticTransaction.scala
  - `PROTOCOL.md`: https://github.com/delta-io/delta/blob/v4.4.1/PROTOCOL.md
  - `SchemaMergingUtils.scala`: https://github.com/delta-io/delta/blob/v4.4.1/spark/src/main/scala/org/apache/spark/sql/delta/schema/SchemaMergingUtils.scala
  - `SchemaUtils.java`: https://github.com/delta-io/delta/blob/v4.4.1/kernel/kernel-api/src/main/java/io/delta/kernel/internal/util/SchemaUtils.java
  - `SchemaUtils.scala`: https://github.com/delta-io/delta/blob/v4.4.1/spark/src/main/scala/org/apache/spark/sql/delta/schema/SchemaUtils.scala
  - `delta-error-classes.json`: https://github.com/delta-io/delta/blob/v4.4.1/spark/src/main/resources/error/delta-error-classes.json
- **C7.**
  - `CatalogOptions.java`: https://github.com/apache/paimon/blob/release-2.1.1/paimon-api/src/main/java/org/apache/paimon/options/CatalogOptions.java
  - `CatalogUtils.java`: https://github.com/apache/paimon/blob/release-2.1.1/paimon-core/src/main/java/org/apache/paimon/catalog/CatalogUtils.java
  - `Identifier.java`: https://github.com/apache/paimon/blob/release-2.1.1/paimon-api/src/main/java/org/apache/paimon/catalog/Identifier.java
  - `Schema.java`: https://github.com/apache/paimon/blob/release-2.1.1/paimon-api/src/main/java/org/apache/paimon/schema/Schema.java
  - `SchemaValidation.java`: https://github.com/apache/paimon/blob/release-2.1.1/paimon-core/src/main/java/org/apache/paimon/schema/SchemaValidation.java
  - `SpecialFields.java`: https://github.com/apache/paimon/blob/release-2.1.1/paimon-api/src/main/java/org/apache/paimon/table/SpecialFields.java
  - `data-distribution.md`: https://github.com/apache/paimon/blob/release-2.1.1/docs/docs/primary-key-table/data-distribution.md
  - `merge-engine/index.md`: https://github.com/apache/paimon/blob/release-2.1.1/docs/docs/primary-key-table/merge-engine/index.md
  - `primary-key-table/index.md`: https://github.com/apache/paimon/blob/release-2.1.1/docs/docs/primary-key-table/index.md
- **C8.**
  - `Columnar.rst`: https://github.com/apache/arrow/blob/apache-arrow-26.0.1/docs/source/format/Columnar.rst
  - `HoodieRecord.java`: https://github.com/apache/hudi/blob/release-1.2.1/hudi-common/src/main/java/org/apache/hudi/common/model/HoodieRecord.java
  - `HoodieSchemaUtils.java`: https://github.com/apache/hudi/blob/release-1.2.1/hudi-common/src/main/java/org/apache/hudi/common/schema/HoodieSchemaUtils.java
  - `Schema.fbs`: https://github.com/apache/arrow/blob/apache-arrow-26.0.1/format/Schema.fbs
  - `SupportsMetadataColumns.java`: https://github.com/apache/spark/blob/v4.3.0/sql/catalyst/src/main/java/org/apache/spark/sql/connector/catalog/SupportsMetadataColumns.java
  - `parquet.thrift`: https://github.com/apache/parquet-format/blob/apache-parquet-format-2.14.0/src/main/thrift/parquet.thrift
- **C9.**
  - `ddl.sgml`: https://github.com/postgres/postgres/blob/REL_19_0/doc/src/sgml/ddl.sgml
  - `func-json.sgml`: https://github.com/postgres/postgres/blob/REL_19_0/doc/src/sgml/func/func-json.sgml
  - `heap.c`: https://github.com/postgres/postgres/blob/REL_19_0/src/backend/catalog/heap.c
  - `indexcmds.c`: https://github.com/postgres/postgres/blob/REL_19_0/src/backend/commands/indexcmds.c
  - `indices.sgml`: https://github.com/postgres/postgres/blob/REL_19_0/doc/src/sgml/indices.sgml
  - `json.sgml`: https://github.com/postgres/postgres/blob/REL_19_0/doc/src/sgml/json.sgml
  - `pg_config_manual.h`: https://github.com/postgres/postgres/blob/REL_19_0/src/include/pg_config_manual.h
  - `pg_opclass.dat`: https://github.com/postgres/postgres/blob/REL_19_0/src/include/catalog/pg_opclass.dat
  - `scansup.c`: https://github.com/postgres/postgres/blob/REL_19_0/src/backend/parser/scansup.c
  - `syntax.sgml`: https://github.com/postgres/postgres/blob/REL_19_0/doc/src/sgml/syntax.sgml
- **C10.**
  - `art.cpp`: https://github.com/duckdb/duckdb/blob/v2.0.1/src/execution/index/art/art.cpp
  - `bind_create_table.cpp`: https://github.com/duckdb/duckdb/blob/v2.0.1/src/planner/binder/statement/bind_create_table.cpp
  - `column_list.cpp`: https://github.com/duckdb/duckdb/blob/v2.0.1/src/parser/column_list.cpp
  - `identifier.hpp`: https://github.com/duckdb/duckdb/blob/v2.0.1/src/include/duckdb/common/identifier.hpp
  - `indexes.md`: https://github.com/duckdb/duckdb-web/blob/91d52bcb53d6d1c021bac96c358602335fdd5f61/docs/2.0/sql/indexes.md
  - `json_type.md`: https://github.com/duckdb/duckdb-web/blob/91d52bcb53d6d1c021bac96c358602335fdd5f61/docs/2.0/data/json/json_type.md
  - `keywords_and_identifiers.md`: https://github.com/duckdb/duckdb-web/blob/91d52bcb53d6d1c021bac96c358602335fdd5f61/docs/2.0/sql/dialect/keywords_and_identifiers.md
  - `sql_quirks.md`: https://github.com/duckdb/duckdb-web/blob/91d52bcb53d6d1c021bac96c358602335fdd5f61/docs/2.0/sql/dialect/sql_quirks.md
  - `types.cpp`: https://github.com/duckdb/duckdb/blob/v2.0.1/src/common/types.cpp
- **C11.**
  - `build.c`: https://github.com/sqlite/sqlite/blob/version-3.54.1/src/build.c
  - `lang_createtable.html`: https://www.sqlite.org/lang_createtable.html
  - `quirks.html`: https://www.sqlite.org/quirks.html
  - `select.c`: https://github.com/sqlite/sqlite/blob/version-3.54.1/src/select.c
- **C12.**
  - `ColumnsDescription.cpp`: https://github.com/ClickHouse/ClickHouse/blob/v26.9.43.13-stable/src/Storages/ColumnsDescription.cpp
  - `MergeTreeData.cpp`: https://github.com/ClickHouse/ClickHouse/blob/v26.9.43.13-stable/src/Storages/MergeTree/MergeTreeData.cpp
  - `data-types/nullable.mdx`: https://github.com/ClickHouse/ClickHouse/blob/v26.9.43.13-stable/docs/reference/data-types/nullable.mdx
  - `default.mdx`: https://github.com/ClickHouse/ClickHouse/blob/v26.9.43.13-stable/docs/reference/settings/server-settings/settings/default.mdx
  - `index.mdx`: https://github.com/ClickHouse/ClickHouse/blob/v26.9.43.13-stable/docs/reference/engines/table-engines/index.mdx
  - `syntax.mdx`: https://github.com/ClickHouse/ClickHouse/blob/v26.9.43.13-stable/docs/reference/syntax.mdx
- **C13.**
  - `docs/schemas`: https://cloud.google.com/bigquery/docs/schemas
  - `docs/tables`: https://cloud.google.com/bigquery/docs/tables
  - `reference/standard-sql/lexical`: https://cloud.google.com/bigquery/docs/reference/standard-sql/lexical
- **C14.**
  - `MappingLookup.java`: https://github.com/elastic/elasticsearch/blob/v9.5.7/server/src/main/java/org/elasticsearch/index/mapper/MappingLookup.java
  - `MetadataFieldMapper.java`: https://github.com/elastic/elasticsearch/blob/v9.5.7/server/src/main/java/org/elasticsearch/index/mapper/MetadataFieldMapper.java
  - `ObjectMapper.java`: https://github.com/elastic/elasticsearch/blob/v9.5.7/server/src/main/java/org/elasticsearch/index/mapper/ObjectMapper.java
  - `document-metadata-fields.md`: https://github.com/elastic/elasticsearch/blob/v9.5.7/docs/reference/elasticsearch/mapping-reference/document-metadata-fields.md

## Fit

This section and the one after it were written after the first adversarial review. They cite the sections above by number and by quotation label rather than quote them again.

### The constraints of this client

Taken from the specification (`docs/specs/transect-client.allium`, at commit `8e0b4d1`) and from `CONTEXT.md`. A leaning is marked as one.

- **K1. A table is a typed definition.** A namespace, a name, a kind (time series, keyed state or snapshot state), a tenant scope, and a set of columns, each named, of one of seven types (boolean, integer, float, text, bytes, timestamp, json), and required or optional (`TableDefinition`, `ColumnDefinition`, `ColumnType`). A row that does not fit is refused whole and nothing is converted (`RefuseInvalidRow`).
- **K2. A keyed state table's key identifies a slot.** The key is the list of key column names of a keyed state table, and "is empty for every other kind"; it is compared as written, order included, until open question 20 is decided (`TableDefinition`). A slot is "one key of a keyed state table, within one tenant marking" (Vocabulary); two rows share a slot when `same_key` says they carry the same key, within the same tenant marking (`shares_slot_with`), and a later value replaces an earlier one in its slot. The specification does not say how `same_key` compares a key's values; it is a black box.
- **K3. The client adds fields of its own to each row it hands over.** Beside each row's values, the hand-over exposes its table's namespace and name, its position, observed time, attribution and tenant (`surface HandOver`). It also carries each table's definition. How the hand-over is carried is open question 15, settled as a push; what the collector and the final store do with names is outside the specification.
- **K4. Declaring fails loudly and changes nothing.** "an exception in Python, an error result in Rust, never a panic" (`LoudFailure`), "because it runs at start-up, where the developer can see it" (`@guidance` of `surface Declaring`). Writing never fails and never blocks (`NeverFailsNeverBlocks`); a row that does not fit is counted, not raised.
- **K5. A table may be declared at any time,** and one declared during a run is usable at once (`DeclareTable`, `OpenCountersForLateTable`). Whether a declaration should be refused during a run is ticket 23's.
- **K6. Columns are known by their names, and carry no ids** (`@guidance` of `surface Declaring`; decided in ticket 20).
- **K7. A table is known by its namespace and name within a confluence, and every declaration names a namespace,** until open question 10 is decided. A namespace is a name only, until open question 9 is decided.
- **K8. One behaviour for Rust and Python** (`CONTEXT.md`, standing guidance). Behaviour lives in the core (`AGENTS.md`).
- **K9. Leanings, not decisions** (`CONTEXT.md`): DuckDB as a possible storage engine for the local databases; an ephemeral pod as the usual host.
- **K10. Standing guidance** (`CONTEXT.md`): follow practice where it exists rather than invent; keep the MVP simple without closing off options; prefer coordination-free solutions.

### Fit of each comparable

For each comparable: which constraints behind its choices this client shares ("holds"), which it does not ("does not hold"), and what it may do for the specification ("use"). Each faces the three differences the ticket names: a table here has typed columns, each required or optional (K1); a keyed table's key identifies a slot (K2); and the client adds fields of its own to each row it hands over (K3). Under `CONTEXT.md`, a comparable **justifies** only with a reason its authors stated and an argument that the reason fits this client; the maintainer reads that strictly, as answered in ticket 15 on 2026-11-25: "The stated reason itself must fit; if the fit depends on an Inferred step, the comparable only informs." A fit that rests on any Inferred step here only **informs**. Where a line argues beyond what a source states, the argument is the researcher's.

- **C1. Prometheus.**
  - Holds: a library inside the host's process (the client libraries); names that reach consumers the library does not control (K3).
  - Does not hold: no typed columns and no declared key, every label being part of identity and every value a string (K1, K2); a server that attaches labels of its own at scrape, where this client adds its fields itself before the hand-over (K3); a pull model, where this client pushes; names written in PromQL and the exposition format, with quoting for names outside the old set; data from old producers kept for years, and escaping for old back ends and query clients (C1), where this client defines no query language and what the collector and store keep is outside the specification (K3). The names Prometheus adds share one label set with the user's, and some are prefixed (`__`) while others are plain words (`le`, `quantile`, `job`, `instance`); the specification names this client's added fields with plain words, beside the values rather than among them; the names a receiver sees depend on the hand-over's form (open question 15; K3).
  - Use: informs. The reason for reserving `le` and `quantile`, "used internally" (prom-9, prom-10), is about a name the library adds in the same set of labels as the user's. Whether this client's added fields (K3) share one set of names with the declared columns depends on the hand-over's form, which is open question 15, and on what the collector does with it, whose internals are outside the specification (Inferred step). The reason for allowing any UTF-8, to store other systems' names (prom-21), is a store's reason, and this client is not the store. The reason that rewriting names cannot be undone and makes them collide (prom-22) is about a store receiving names from producers it does not control. It reaches this client only if something downstream rewrites its names (K3; Inferred step). The reason a code comment gives for checking derived suffixes, that the text format and the server add them while flattening summaries and histograms (prom-13), has no counterpart in the specification, which derives no name from a declared one. The reason for keeping a registry consistent after a metric is unregistered (prom-25) concerns removal, and nothing removes a declared table here (comment above `entity Confluence`).
- **C2. OpenTelemetry.**
  - Holds: a library inside the host's process; an SDK may fail at initialisation and not later (otel-20), where this client's declaring fails loudly and is guided to run at start-up (K4); names that reach a collector, and perhaps a store behind it, whose name rules the specification does not state (K3).
  - Does not hold: instruments have no typed columns and no declared key, and attribute keys are given with each measurement (K1, K2); a table here may be declared at any time (K5), where OpenTelemetry forbids failing after initialisation; within a `Metric`, a stream is identified by its whole attribute set (otel-5), and an instrument by its name, kind, unit and description (`api.md` L192-L196, not quoted), where a slot here is identified by declared key columns (K2); many back ends with different name rules, handled in the exporters (otel-21), where a run here hands over to one collector, and what is behind it is outside the specification (K3).
  - Alike in one respect: the specification reserves attribute names beginning `otel.`, which no code read enforces. It carries the scope apart from a point's attributes, and the scope becomes labels only on export to Prometheus, where a clashing scope attribute is dropped and other clashing labels are merged (otel-9, otel-10). In the specification's hand-over, this client's added fields likewise sit beside `row.values` (K3). Whether they ever meet the columns in one set of names depends on the hand-over's form and on what receives it (open question 15; Inferred step).
  - Use: informs. The meter's stated reason as a namespace, that two libraries may use one metric name without colliding (otel-18), bears on open question 10, but the fit rests on whether several libraries in one process declare tables through one client, which the specification does not say (Inferred step). The reason for returning a working instrument for a duplicate, that users still need to measure (otel-17), has no counterpart in today's specification, where a declaration that repeats a namespace and name with any difference fails loudly (`DeclareTable`, K4); whether that should hold during a run is ticket 23's. The reason for keeping the first spelling seen (otel-22) concerns names compared with case folded; how names are compared here is part of open question 20. The reasons for a longer limit (otel-23) and for a narrow grammar, compatibility with every backend (otel-29), fit only through the names developers choose here and what the collector and any store behind it accept (K3; Inferred step). Views, the way out of the grammar (otel-27, otel-28), have no counterpart in the specification. The stated reason for the Rust SDK's switch, names from third-party libraries, legacy systems and OS counters that users cannot easily change, and whose back ends already accept them (otel-31, otel-33, otel-32), fits only if developers here declare tables whose names come from such systems and the collector and any store behind it accept those names (K3), which the specification does not say (Inferred step). The switch itself has no counterpart in today's specification, which says nothing about which characters, lengths or cases a name may have; that is part of open question 20.
- **C3. Avro.**
  - Holds: a definition read by parties other than the one that wrote it, as this client hands its definitions to a collector, and the collector and what is behind it may be written in other languages (K3). Typed fields (K1); whether Avro's rules on an absent field bear on required and optional columns was not examined.
  - Does not hold: code generated from names in many languages; schemas stored in data files read by later and other implementations, where this client's on-disk form is private; no key (K2); no fields of the library's own (K3); schemas passed through from other systems, the case avro-14 gives its reason for, where here a developer declares each table (`DeveloperDeclaresTable`). The specification does not say whether a declaration is ever generated from another system's schema.
  - Use: informs. The stated reason for ASCII names, interoperation across languages (avro-9, by AVRO-1022's reporter; JIRA records no role), fits only if this client's names reach code or systems whose identifier rules differ, which depends on the collector and the final store (Inferred step).
- **C4. Protocol Buffers.**
  - Holds: names checked when a definition is built, by the compiler and again when a runtime builds a descriptor pool (C4), before any data uses it, as declaring here fails loudly (K4); here a table may also be declared during a run (K5); typed fields (K1), though how Protocol Buffers marks a field present or absent was not examined.
  - Does not hold: code generation and a JSON form derived from names (pb-2, pb-10); fields identified on the wire by number, where columns here are known by their names and carry no ids (K6); no record key (K2); the library reserves field numbers, not names, and adds no named field of its own to a message, where this client adds named fields to each row (K3).
  - Use: informs. The stated reason for checking reserved numbers at compile time only, that old binaries must load new descriptors (pb-8), has no counterpart here: the client checks its own declarations in its own process. The stated reasons for packages, to prevent name clashes and keep a proto portable (pb-6, pb-7), bear on open question 10 through whether several parties in one process declare tables through one client, which the specification does not say, or whether tables declared by different applications meet in one collector or a store behind it, which is outside the specification (K3); either step is Inferred.
- **C5. Iceberg.**
  - Holds: identifier fields say when two rows are the same entity (ice-4), as a key here identifies a slot (K2); columns that may be optional, as a column here may be (K1).
  - Does not hold: Iceberg does not enforce uniqueness (ice-4), where a slot here holds one latest value (K2); many engines compare identifier values (ice-10), where this client's comparison is one core's, though the collector and the final store may compare too (K3, K8); columns found by field id (ice-1), where columns here carry no ids (K6); no fields of the format's own beside a row's values, other than metadata columns kept apart by id (ice-6); SQL, in which "null is never equal to null" (ice-11), while this client defines no query language, though a store behind the collector may (K3); default values, which Iceberg did not yet support and which the comment quoted as ice-12 weighs ("If we supported default values"), while a column here has no default (`ColumnDefinition`) and a row missing a required column is refused (K1).
  - Use: informs. The stated reason for refusing float and double, that implementations "would probably have bugs handling signalling NaN values and -0" (ice-10), fits only if `same_key`, or a system downstream, would compare floating-point keys inconsistently; `same_key` is a black box in the specification (K2), so the step is Inferred. The reasons for refusing optional fields, to avoid null values in identifiers (ice-5), SQL's null semantics and "the ambiguity" (ice-11, ice-12), fit only once it is decided what an absent value means to `same_key` (Inferred step).
- **C6. Delta Lake.**
  - Holds: the system adds columns of its own beside the user's (Change Data Feed, delta-3), as this client adds fields to each row it hands over (K3).
  - Does not hold: a table stored as Parquet files and read by Spark, where this client's on-disk form is private and its storage engine undecided (DuckDB is a leaning, K9); column mapping by physical name and id (delta-7), where columns here carry no ids (K6); no key (K2). Columns are typed (K1); Delta's rules on nullable columns were not examined.
  - Use: informs. The stated reason for refusing the Change Data Feed names, that they "be used internally as metadata" (delta-3), fits only if this client's added fields and its columns meet in one set of names, which depends on the hand-over's form (Inferred step). The stated reason for refusing some characters, that Parquet does not accept them (delta-6), is disputed (C6). The stated reason for refusing Variant in a partition column, that it is not comparable (delta-2), is about partition columns. The specification declares none, and a partition column is not a key (Inferred step).
- **C7. Paimon.**
  - Holds: a primary-key table keeps one row for each key, by default its latest (C7), as a slot here holds the latest value (K2); system fields written beside the user's columns in each row (paimon-8), as this client adds fields to each row it hands over (K3); typed columns, each nullable or not (K1).
  - Does not hold: columns that carry field ids, with the system's fields given ids from a reserved range (C7), where columns here are known by their names and carry no ids (K6); storage sorted and merged by key, which needs an order on the key's type (paimon-11), where `same_key` here needs only to say whether two keys are the same (K2; that it needs no order is Inferred from its definition); several SQL engines reading one table (paimon-6).
  - Use: informs. The stated reason for refusing a variant key at creation, that a key type without a comparator fails at runtime (paimon-11), fits only if `same_key` could fail for some of this client's seven types, which the specification does not say (Inferred step). The stated reason for allowing nullable keys as an option, that upstream systems produce null key components (paimon-12), is about data from such systems. Here the application writes each row (`ApplicationWrites`), and the specification does not say whether its rows carry data from other systems whose keys have absent parts. The reason fits only through that, and through what an absent value would mean to `same_key` (K2; Inferred step).
- **C8. Spark, Hudi, Arrow and Parquet.**
  - Holds: Spark's interface faces the same choice as K3, a system column and a user column of one name.
  - Does not hold, as far as was read: Spark is a query engine, and Arrow and Parquet are file formats. Each was read for one theme only, and Hudi's record keys were not examined (C8). How their declarations, keys and nullability compare with K1 and K2 was not examined.
  - Use: informs. Spark's stated reason for renaming its column, that a user's column made the system's unreachable (spark-3), fits only if a consumer of this client's hand-over reaches the added fields and the columns by one set of names (Inferred step).
- **C9. PostgreSQL.**
  - Holds: a declaration is checked once, as a whole, and refused with an error (pg-10), as declaring fails loudly here (K4); typed columns, each nullable or not (K1); system columns kept for each row (pg-8), as this client adds fields to each row (K3).
  - Does not hold: names written in SQL text, with key words and quoting; a key enforced by a B-tree, which needs an order (C9), where `same_key` needs only sameness (K2, Inferred); `json` kept as its exact text, with no ordinary comparison operators, and `jsonb` compared by value (C9), where how `same_key` compares a JSON value is not defined (K2); a second row with the same key refused (pg-5), where here it replaces the first in its slot (K2); a server shared by many users; a name's stored size fixed in the catalogue (pg-16), where how this client stores names is private and undecided (K9).
  - Use: informs. The stated reason for refusing system column names, that they are "implicitly defined by the system" (pg-8), fits only if this client's added fields share a set of names with its columns. In the specification's hand-over they are separate fields beside `row.values` (`surface HandOver`), so the fit depends on how the collector or a store flattens them (Inferred step). The stated reasons for schemas and a search path (pg-14, pg-17, pg-18, pg-19) concern SQL text that many users write against one server. They bear on open question 10 only through whether several parties declare tables through one client, which the specification does not say, or whether tables declared by different applications meet in one collector or a store behind it, which is outside the specification (K3); either step is Inferred. The reason of logical groups that are easier to manage (pg-20) is a reason for having schemas, not for requiring one or for a default; whether it fits depends on what a namespace promises beyond a name, open question 9 (Inferred step).
- **C10. DuckDB (a leaning).**
  - Holds: an engine embedded in the host's process, with typed columns, each nullable or not (K1).
  - Conditional on the leaning: if the local databases were DuckDB (a leaning, not a decision, K9), and if each declared namespace, table and column became a DuckDB schema, table and column one for one, which nothing in the specification decides, then two columns, or two tables in one namespace, whose names differ only in case could not both be created (duck-1); and if DuckDB compared a key's values, a JSON key would be compared as text (Inferred, conditional on each).
  - Collisions: a user column named `rowid` hides DuckDB's `rowid` pseudocolumn and is not refused (duck-7). That is one system's choice for a name it adds itself, beside SQLite's (sqlite-3). Suppose the local databases were DuckDB (K9) and this client's added fields became DuckDB columns beside the declared ones; nothing in the specification decides either. A declared column of the same name would then be refused as a duplicate (`column_list.cpp` L38-L51), not hidden (Inferred, conditional; K3).
  - Does not hold: names written in SQL text; a primary key that makes its columns required (duck-4), where the specification does not say whether a key column must be required (K2; open question 20); a second row with the same key refused (as under "Uniqueness enforced"), where here it replaces the first in its slot (K2); the leaning itself is not a decision. The local databases are not the hand-over: their form is private, and what the collector receives is a separate matter (`CONTEXT.md`, "What is transmitted").
  - Use: informs, and only as a leaning. Its stated reason, interoperation with tools that compare names with case kept (duck-3), explains why it keeps the case of names it already compares with case folded; it gives no reason for folding them. It is a reason about its own users' tools.
- **C11. SQLite.**
  - Holds: a library embedded in the host's process.
  - Does not hold: a rule, once shipped, kept for compatibility with a very large number of existing database files even when its authors call it a bug (sqlite-5, sqlite-6), where this client has no files yet and no rule has shipped; names written in SQL text; dynamically typed columns outside `STRICT` tables, where columns here are typed (K1); a second row with the same key refused when it is inserted (as under "Uniqueness enforced"), where here it replaces the first in its slot (K2); a NULL put into an `INTEGER PRIMARY KEY` replaced by a new integer (sqlite-10), where a row that does not fit is refused whole and nothing is converted (K1).
  - Alike in one respect: SQLite declares a kind of table apart from its key, and a `WITHOUT ROWID` table must have one (sqlite-13). This client also declares a kind apart from a key (`kind` and `key` in `TableDefinition`); the specification says the key "is empty for every other kind" (comment above `TableDefinition`), and does not say whether a keyed state table's key may be empty; `DeclareTable` refuses no declaration for its key (K2).
  - Collisions: a user column named `rowid` hides SQLite's rowid (sqlite-3), a name the system adds to every ordinary table, as this client adds fields to each row it hands over (K3). Whether this client's added fields and its columns meet in one set of names is a matter of the hand-over's form (Inferred step).
  - Use: informs. Its stated reason for keeping nullable keys is compatibility with what already exists (sqlite-5), which bears on the cost of changing a rule after it ships, not on which rule to choose.
- **C12. ClickHouse.**
  - Holds: typed columns, nullable only when declared `Nullable` (K1).
  - Does not hold: the key is a sort order and need not be unique (ch-1, ch-9), where a key here identifies a slot holding one value (K2); a column store whose checks run when a table is created and partly again on load (ch-5); virtual columns returned only when named (C12), where this client's added fields come with every row it hands over (K3); names written in SQL text.
  - Use: informs. The maintainer refused nullable keys by default, citing "multiple potential complications" in the code for key conditions and comparisons (ch-6), and issues seen once Nullable was allowed in a minmax index (ch-7). Both are about ClickHouse's own index analysis. They reach this client only through what `same_key`, a black box, would do with an absent value (K2; Inferred step).
- **C13. BigQuery.**
  - Holds: typed columns, each nullable or not (K1); columns the service exposes beside the user's, as this client adds fields of its own (K3). That its reserved prefixes name those columns is Inferred (C13).
  - Does not hold: a hosted warehouse whose keys are hints and never checked (bq-5), where a key here identifies a slot (K2); names written in SQL text.
  - Use: informs. No stated reason was found for its key types or its reserved prefixes, so it cannot justify on them. The one reason found, for declaring keys that are not enforced, that the optimiser can use them in joins (bq-8), has no counterpart here, where a key identifies a slot (K2).
- **C14. Elasticsearch.**
  - Holds: fields of the system's own on every document, as this client adds fields to each row (K3).
  - Does not hold: a document store addressed by request parameters; no typed table declaration of this client's kind (K1), and no key examined (K2).
  - Use: informs. No stated reason was found for refusing metadata fields in a document. The one reason found, for tying the whitespace rule to a version, that blank names were once accepted in mappings and not in documents (`ObjectMapper.java`), concerns indexes made by earlier versions, where this client has none yet.

No comparable justifies. Each stated reason that a Use line above weighs reaches this client only through a step the specification leaves open or the researcher inferred, most often the hand-over's form (open question 15) and what receives it (K3), or what `same_key` does with a key's values (K2); or it has no counterpart in today's specification (C1, C2, C4, C13); or it concerns the comparable's own users' tools or its existing files (C10, C11, C14); or its own premise is disputed (delta-6, C6). A stated reason no Use line weighs has no argument here that it fits, so under `CONTEXT.md` it informs at most. For BigQuery's key types and reserved prefixes, and for Elasticsearch's refusal of metadata fields, no stated reason was found (C13, C14).

## What the findings bear on in the specification

This section reports what the evidence bears on. It recommends no answer and decides nothing. Open questions are named by their number and gist at the time of writing.

### Open question 20: what makes a declaration valid

The question has four parts. For each, the evidence is summarised under "Comparables that chose otherwise"; this section says what of it touches this client's constraints, and what is not known.

- **Which table, namespace and column names are allowed.**
  - The comparables range from an ASCII grammar to any UTF-8, with a list of refused characters in between, and differ on case: compared as written, compared with case folded, or folded on input. Two stated reasons recur. For a narrow grammar, interoperation with other languages and tools (avro-9, whose author later proposed accepting names liberally, avro-15; pb-10, enforced by default from Edition 2024, pb-11) and compatibility with every backend (otel-29). The Avro reasons (avro-9, avro-10, avro-11, avro-14) come from AVRO-1022, where JIRA records no role for either speaker (C3). For a wide one, holding names other systems produce (prom-21), and that rewriting names to fit a narrow grammar cannot be undone and makes them collide (prom-22).
  - Other stated reasons bear on case and on reserved words: Unicode case folding of names was left out for want of infrastructure (pg-13), and SQLite left it out of `upper()` and `lower()` because its rules were in flux and its tables are large (sqlite-15, sqlite-7; that the reason extends to names is Inferred); case-insensitive names keep their case for tools that compare names with case kept (duck-3); the first spelling seen is kept as the least surprising (otel-22); key words stay usable as names so that old schemas keep working (sqlite-14); collisions made by rewriting names are left undefined because they would occur when data is written, before any migration to UTF-8, and the case of old and new producers mixed is judged "contrived-enough" not to support (prom-29, prom-23, prom-30); names are accepted liberally so that schemas from other systems pass through (avro-14); and a name is one byte shorter than its stored size because a trailing zero byte is kept (pg-16).
  - What it touches here: the client hands its definitions and rows to a collector (K3), whose rules, and those of any store behind it, are outside the specification. If the local databases were DuckDB, a leaning (K9), and its schemas, tables and columns were the declared ones one for one, which nothing decides, its comparison of names with case folded would apply to column names and to table names within a namespace (C10; Inferred, conditional). Today the specification compares namespace and name with `=` to tell a new table from an existing one (`DeclareTable`), and the whole definition, column and key names included, to tell an identical redeclaration (`RedeclareIdenticalTable`); both read as comparisons as written, and it says nothing about case.
  - Not known: what the collector or the final store accepts; whether names are compared with case folded anywhere downstream.
- **Which columns may form a keyed table's key, and whether their order matters.**
  - On types: floating point is allowed by some (PostgreSQL orders NaN so that it can be, pg-12) and refused by others (with a stated reason, ice-10); JSON-like values are refused by Iceberg (read from the code, not run), Paimon, Delta's partition columns, BigQuery and, Inferred, PostgreSQL's `json`, with comparability as the stated reason where one is given (paimon-11, delta-2), and allowed by PostgreSQL's `jsonb` (read from the code, not run) and, Inferred, by DuckDB, where text comparison makes whitespace and key order count, and by OpenTelemetry's map values. Boolean is allowed by every comparable that lists key types, and bytes by all of them but Protocol Buffers' map keys; for several of each the finding was read from the code, not run, or Inferred. Timestamp is allowed by Iceberg, PostgreSQL and BigQuery, and, Inferred, by Paimon and DuckDB; Protocol Buffers' map keys admit only integral and string types (pb-4), and OpenTelemetry's attribute values have no timestamp type (otel-6 and the list it opens). On optional columns: refused, made required, or allowed with NULLs either distinct or equal (sqlite-8, paimon-7). On order: a set in some, a list whose order sets a sort order or an index's use in others; no source read gives order a role in whether two keys are the same (Inferred from the sections above).
  - What it touches here: a key identifies a slot through `same_key` (K2), a black box whose comparison of floating-point, JSON and absent values the specification does not define. The specification compares the key "as written, order included, until open question 20 is decided" (`TableDefinition`). Whether a key column must be declared, required or unrepeated, and whether a keyed state table's key may be empty, is not stated.
  - Not known: how `same_key` treats NaN, -0, JSON text or an absent value; how Paimon, DuckDB and ClickHouse treat NaN and -0 in their keys (not examined).
- **What happens to a column name that collides with a field the client adds.**
  - The comparables refuse it, let the user's column hide the system's, rename one side, merge or drop, or do not check. The stated reasons found: the system defines the name itself (pg-8, prom-9, prom-10, delta-3); a user's column made the system's unreachable (spark-3); a prefix keeps the system's names apart from the user's (pg-15, for system tables; ch-4, for virtual columns); and Iceberg finds columns by id and keeps its metadata columns in a reserved range of ids (ice-1, ice-6), from which it is Inferred, not stated, that this is why it keeps names apart by id rather than refusing them.
  - What it touches here: in the specification's hand-over, each row carries its table's namespace and name, its position, observed_time, attribution and tenant, beside `row.values` and not inside it (`surface HandOver`). Those are the specification's names. The hand-over's form, and so the names a receiver sees, is open question 15. Whether these fields and the columns meet in one set of names depends on that form and on how the collector or a store lays them out; the collector's internals are outside the specification.
  - Not known: the hand-over's form (open question 15 settles only that it is pushed); what the collector does with a row.
- **When the check runs.**
  - The comparables check at declaration, at registration, at first use, at each write or downstream, each as listed under "When the check runs"; several let a check be switched off or skipped on load. The stated reasons found: failing at creation rather than at runtime (paimon-11); never failing the application after initialisation (otel-19, otel-20), and returning a working instrument for a duplicate registration so that users can still measure (otel-17); reading data already written even when its names are invalid (avro-10, avro-11); old programs loading new schemas (pb-8); a table stored by an earlier version staying loadable (ch-8); and, for a switch that turns a name check off, users keeping names they cannot easily change, whose back ends already accept them (otel-31, otel-33, otel-32; opposed by a contributor, otel-34).
  - What it touches here: declaring already fails loudly and changes nothing (K4), with the two refusals it has today. Whether that holds for a table declared during a run is ticket 23's (K5).

### Open question 10: one namespace per table, and a default namespace

- The comparables put every table in exactly one namespace with a named default (PostgreSQL, DuckDB, SQLite, ClickHouse, Paimon), make one optional and leave it empty or absent (Avro, Protocol Buffers, Iceberg), require one to be named (BigQuery), require one and tolerate an empty one with no default (OpenTelemetry's meter, otel-16), or have none (Prometheus, Delta's protocol). They differ on levels: one, two, any number, or one flat string. The stated reasons found are for having namespaces: to let separate parties use one name without colliding or interfering (otel-18, pg-19, pg-14, pb-6, pb-7), and to organise objects into logical groups that are easier to manage (pg-20). For a default found on a search path, PostgreSQL gives that qualified names are tedious and that a schema name is best not wired into applications (pg-17), and names a cost, that like-named objects in different schemas make a query's targets less certain (pg-18). Iceberg reserves a character in namespace levels as a separator (ice-15).
- What it touches here: every declaration names a namespace today, and a table is known by its namespace and name (K7); a namespace is a name only (open question 9, not researched here). The reasons about separate parties address several parties using one set of names. Here that could arise if several libraries in one process declare tables through one client, which the specification does not say, or if tables declared by different applications meet in one collector or a store behind it, which is outside the specification (K3). PostgreSQL's reason of logical groups (pg-20) is a reason for having schemas, not for requiring one or for a default; whether it fits depends on what a namespace promises beyond a name, open question 9 (C9; Inferred step).
- Not known: how a default namespace, if any, would appear in the hand-over or downstream.
