# Research: how an application and its components identify themselves

- **Ticket:** `issues/31-research-how-an-application-and-its-components-identify-themselves.md`. It bears on `surface HandOver` of `docs/specs/transect-client.allium` and on open questions 9, 10, 13, 15, 20 and 25, and resolves none of them.
- **Sources read:** 2026-12-04 (UTC), which was 2026-12-03 in the maintainer's local time (UTC−8). Every link below was read that day.
- **Web research:** authorised by the maintainer on 2026-12-03 (local time) for this ticket, read-only, for the agent working it, its survey and triage subagents, and its Codex and `agy` reviewers. Nothing was posted, filed or sent.
- **State of this file:** complete, handed back on 2026-12-04 (UTC). The findings, up to "Ticket 30", passed the first adversarial review in two rounds. This client's constraints, "Fit" and "What the findings bear on" were written after it, and the second review covered the whole file in two rounds. The fixes after the first review's last round were reviewed by the second; the fixes after the second review's last round were not reviewed again. Nothing here recommends an identity scheme, edits the specification or answers an open question.

## How the sources were checked

- **Survey.** Three survey subagents each took one group: telemetry (A), logs and events (B), and data pipelines (C). Each was given leads from the author's memory, to confirm or refute, and research 12, 15, 21 and 23 as places to find links, not as evidence. Each fetched every source itself with `curl` or the GitHub CLI, read-only, saved the raw text with a manifest of fetch times, and checked its own quotations by machine against that text. The leads they refuted are listed under "Leads the surveys refuted". The author fetched RFC 9562 (D1) and OpenTelemetry's community-members file.
- **Pins.** Source and documentation files are pinned to the latest release tag on the read date, resolved from each project's releases or tags. Where a project has no release, or its releases do not cover its documentation, the file is pinned to its newest tag or a commit: `prometheus/docs` at `9124693`, `getsentry/sentry-docs` at `cb071ae4a65d`, `snowplow/documentation` at `73245036`, `statsd/statsd` at its newest tag `v0.10.2` (2023), and the old OpenLineage `Naming.md` at `e1f41b2`. Pages with no versioned form are cited with the read date and called unpinned where it matters: Datadog's documentation, Elastic's 2020 blog post and Fleet page, Confluent's Schema Registry pages (serializers, schema evolution and schema validation), Kafka's Javadoc for 4.4 on `kafka.apache.org`, RudderStack's common-fields page, the Snowplow and OpenLineage blog posts, the KIP pages on Apache's wiki, two Google Docs exports (the KIP-98 design document and OpenTelemetry's identity proposal), and two Wayback Machine snapshots (Flickr 2008 and Etsy 2011), used because the original sites no longer serve the posts or refused the fetch.
- **Condensing.** The three reports were condensed into the sections below. Quotations were moved unchanged, each under a `Source:` line naming its link and its labels, such as `(quoted as A1.3)`; the text uses those labels to refer back. Two exceptions. Thirteen quotations from HTML pages (A3.1, A3.3, A3.6, A4.9, A4.11, B2.26 to B2.30, C3.10, C3.12 and C3.13) had spaces before punctuation that came from the surveys' tag stripping, not from the pages; they were corrected to the pages' text. Four code excerpts (C3.2, C3.6, C3.9 and C5.9) were turned from code blocks into blockquotes so that the machine check covers them. Mimir's HA and tenant pages were read by two groups; group A's quotations of them duplicate C5's and were folded into C5.
- **Machine check.** Every blockquote was checked again by the author's own script, which fetches each cited source itself into an empty cache, independently of the surveys' saved files:
  - a file on GitHub through `raw.githubusercontent.com`;
  - an issue, pull request, comment, review comment or commit through the GitHub REST API, and a quotation cited to one comment against that comment alone;
  - an RFC as plain text, with its page headers, footers and form feeds removed;
  - any other page as HTML, decompressed where the server sent gzip, with the tags stripped and entities unescaped, so inline code appears without backticks.

  A quotation that matches only once whitespace is collapsed, because the source wraps differently, indents code or comment lines, or is an RFC, is still verbatim in its wording. Eight quotations from HTML pages match only once all whitespace is ignored, because the stripped page runs table cells or list items together with no space between them: A3.1, A3.9, C1.30, C3.10 to C3.14. At the draft there were 400 blockquotes from 145 distinct links: 272 matched character for character, 120 once whitespace was collapsed and 8 once all whitespace was ignored, and none was missing. The triagers of the first review added quotations from sources they fetched themselves (A1.75 to A1.77, A2.30, A3.10, A4.19, A4.20, C1.42 to C1.46, C2.20, C2.21, C3.16 to C3.22, C5.23 to C5.25 and D1.11 to D1.13). After the first review's first round, each source was fetched again into an empty cache: 427 blockquotes from 154 distinct links, 292 matching character for character, 127 once whitespace was collapsed and 8 once all whitespace was ignored, and none missing. The second round's triagers added A1.78 to A1.81, A2.31, A2.32, A3.11 to A3.15, A4.21, B4.41, B4.42, C1.47 to C1.58, C2.22 to C2.27, C3.23 to C3.27 and C4.36 to C4.45, each from a source they fetched. After the first review's second round, each source was fetched again into an empty cache: 474 blockquotes from 171 distinct links, 327 matching character for character, 139 once whitespace was collapsed and 8 once all whitespace was ignored, and none missing. The triagers of the second review's first round added A1.82 to A1.84, B3.31 to B3.33, C1.59 to C1.61, C3.28 and C3.29. After that round, each source was fetched again into an empty cache: 487 blockquotes from 178 distinct links, 336 matching character for character, 143 once whitespace was collapsed and 8 once all whitespace was ignored, and none missing. The triager of the second review's second round added A3.16, B2.51, B2.52, C1.62 to C1.64, C2.28 to C2.30 and C4.46, and the author added D1.14 after the maintainer's answer on D1. At the last check, after every review and the maintainer's answer, each source was fetched again into an empty cache: 498 blockquotes from 178 distinct links, 347 matching character for character, 143 once whitespace was collapsed and 8 once all whitespace was ignored, and none missing.
- **What the machine check does not cover.** A short phrase quoted inside a sentence was checked by a second script against the same fetched sources and, for quotations from this repository, against the specification (with its comment markers removed), `CONTEXT.md` and the ticket at `bf6deef`. Phrases it could not match automatically were read by hand: section titles, search strings and the surveys' leads, which are not quotations of a source; and four quotations from sources no blockquote cites, each checked against that source: ECS `schemas/organization.yml` at `v9.5.0`, duglin's comment `493268454` on CloudEvents pull request #391, the KIP-98 design document's section titles, and OpenLineage commit `f9c727a`.
- **Speakers.** Each stated why names its speaker. For GitHub, the role given is the `author_association` GitHub returned on the read date (`OWNER`, `MEMBER`, `COLLABORATOR`, `CONTRIBUTOR`, `NONE`), which describes the account's relation to the repository now, not when the comment was written. Where a project's own record names a role, it is given too:
  - OpenTelemetry's `community-members.md` (`open-telemetry/community` at `2d59ee3`, read 2026-12-04) lists jsuereth and jpkrohling on the Governance Committee; tigrannajaryan, jack-berg and jmacd on the Technical Committee; yurishkuro as emeritus of both; and dyladan as emeritus of the Governance Committee. Oberon00, tsloughter, aknuds1, krajorama and brettmc are not listed there; their roles are GitHub's alone.
  - CloudEvents' `OWNERS` at `ce@v1.0.2` lists duglin under `admins:` (B3.28).
  - ECS's `CODEOWNERS` at `v9.5.0` gives the whole repository to `@elastic/ecs` (B2.50).
  - statsd's `MAINTAINERS.md` names Daniel Schauenberg and Elliot Blackburn; that they are the GitHub accounts mrtazz and elliotblackburn is Unverified.

  A reason given by a user, a reviewer or a third party is labelled as such and is not the authors' stated why.
- **Labels.** "Inferred" marks a reason or a consequence the researcher worked out that no source states. "No stated rationale found" gives where was looked. "Unverified" marks what no primary source confirmed. The mapping of each comparable's terms onto this client's (a producer, a component, a run, a tenant-like key) is the researcher's.

## What the specification proposes

Quoted from `docs/specs/transect-client.allium` at commit `bf6deef`, not judged.

- **A run and its id.** One establish is one run ("each establish is one run", Scope). A run's id is "a UUIDv7" (`entity Run`), made at establish by `uuid_v7(now)` (`EstablishProductionCore`), where "uuid_v7(time) is a new UUIDv7" (black box functions). A new establish makes a new run, so a process that establishes again, or a pod that restarts, hands over under a new id.
- **What a hand-over says about where its rows came from.** `surface HandOver` exposes `run.id` and `run.last_position`; for each table, its definition's `namespace`, `name`, `kind`, `tenant_scope`, `columns` and `key`; and for each row, its table's `namespace` and `name`, and its `position`, `observed_time`, `attribution`, `tenant` and `values`. Nothing in it names the application, service, instance, version or component that produced the rows.
- **The collector.** "A collector: the party a run's stored rows are handed to. Its internals are outside this module." (`entity Collector`) "The collector's internals, publishing, projection and object storage." are excluded (Scope, Excludes). "A run hands over to one collector, and only it confirms. The rules do not model which collector that is: they accept a confirmation from any collector." (`rule ConfirmPosition`)
- **How a table is known.** "Within a confluence a table is known by its namespace and name (until open question 10 is decided)." (comment above `rule DeclareTable`) A conflicting declaration is refused only within its own confluence (`DeclareTable`).
- **A tenant.** A client handle's tenant is "an opaque identifier (open question 2)" (`entity ClientHandle`), and each row is marked `attributed`, `unattributed` or `untenanted` (`enum Attribution`).
- **The open questions this ticket names,** as worded at `bf6deef`:
  - 9: "Should a namespace promise anything beyond a name? Until decided, it is a name only."
  - 10: "Does every table belong to exactly one namespace, and is there a default namespace? Until decided, every declaration names one, and a table is known by its namespace and name."
  - 13: "Should a declaration carry a version or a definition hash?"
  - 15: "In what form is the hand-over carried? Settled: the client pushes it to the collector."
  - 20: "What makes a declaration valid: which table, namespace and column names are allowed, which columns may form a keyed table's key and whether their order matters, and what happens to a column name that collides with a field the client adds? Until decided, the only declarations refused are one that omits the tenant scope and one that conflicts with an earlier declaration."
  - 25: "Should a hand-over also carry the stored position? […] Until decided, a hand-over carries only the run id and last_position once per run, as the maintainer confirmed."
- **What `CONTEXT.md` records beside it.** Under "Changed definitions": "OpenTelemetry and Prometheus check nothing across processes and keep conflicting versions side by side downstream. The maintainer chose this for the MVP." Standing guidance: "as much as possible we should strive for coordination free solutions or at least low coordination." Leanings, not decisions: "The most common host is an ephemeral cloud environment such as a Kubernetes worker pod."

## The findings at a glance

Each cell is a summary of the section it names, with the labels of the quotations it rests on. "Mandatory" is used only where a source says MUST, REQUIRED or "required"; a SHOULD, a "recommended" or a "Yes" in a table is given as such.

**What a producer states, how unique it is, and its parts**

| Comparable | What a producer states | Uniqueness, and who ensures it | A component inside an application | A run or session id |
| --- | --- | --- | --- | --- |
| A1 OpenTelemetry | `service.name` is the one service attribute the SDK MUST provide, defaulting to `unknown_service:<executable>` (A1.1, A1.2). `service.instance.id`, `service.namespace` and `service.version` are not in that list | The name, namespace and instance id triplet MUST be globally unique, an obligation on whoever sets the id; nothing read enforces it (A1.3, A1.34, A1.41). A random UUID is recommended (A1.4). A proposal to require the id was not adopted (A1.45) | The instrumentation scope, given when a Meter, Tracer or Logger is obtained; it SHOULD identify the unit of software (A1.19, A1.21) | None. A random instance id changes at every restart (A1.52) |
| A2 Prometheus | Nothing about itself is required; the server attaches `job` and `instance` (A2.2). Through the Pushgateway, a pusher names a group and `job` is required in it (A2.21) | `job_name` "must" be unique in the server's configuration, and a configuration that repeats one fails to load (A2.6, A2.30); `instance` is the scraped address unless relabelling sets it (A2.31). A producer's own `job` or `instance` is renamed by default (A2.4) | A metric-name prefix, in a style guide that is "not required" (A2.8, A2.9), and labels (A2.15) | None |
| A3 Datadog | Three reserved tags, `env`, `service` and `version`; the page read gives no MUST (A3.1), and, in its Kubernetes instructions, the environment variables that carry them are "only required if you are using APM" (A3.10); in Kubernetes an `env` given to the Agent is the default on APM spans, and for APM in containers Datadog can set `version` itself (A3.11 to A3.14). A log's service defaults to the container's short image name when no Autodiscovery logs configuration is present (A3.7) | Not addressed in the pages read | Not addressed | None |
| A4 statsd | A name, a value and a type; nothing about the producer (A4.1) | None: values from every producer of a name are aggregated (A4.3, A4.7) | Only in the name the producer chooses | None |
| B1 Syslog (RFC 5424) | HOSTNAME, APP-NAME, PROCID and MSGID in every message, each of which may be the NILVALUE (B1.24, B1.25); HOSTNAME and APP-NAME are SHOULDs (B1.2, B1.4) | Nothing is unique by construction; HOSTNAME prefers an FQDN (B1.2). Enterprise numbers in structured-data names come from an IANA registry (B1.35) | No field; MSGID names the type of message (B1.11) | A change of PROCID means a discontinuity, and the RFC says it is not a reliable sign of a restart (B1.7, B1.9) |
| B2 Elastic Common Schema and Beats | Only `@timestamp` and `ecs.version` are required (B2.14, B2.15); `service.*` fields are optional | SHOULD-level wording, left to the operator (B2.2, B2.3). Beats keeps a persisted `agent.id` and a new `agent.ephemeral_id` at every start, both random UUIDs (B2.39 to B2.42) | `event.module`, `event.dataset` and `service.node.roles` on each event (B2.20, B2.21) | `ephemeral_id` beside the stable id on each event (B2.5, B2.10) |
| B3 CloudEvents | `id`, `source`, `specversion` and `type` are REQUIRED (B3.2, B3.5) | `source` + `id` MUST be unique, an obligation on producers; a unique `source` per producer is only a MAY; how is out of scope (B3.1, B3.4, B3.13) | Sub-structure in `source`, or `subject` (B3.10) | None |
| B4 Sentry | `event_id`, `timestamp` and `platform` on every event (B4.39); release, environment and server name are optional (B4.3), environment defaulting to `production` (B4.7, B4.27); the SDK's name and version are required in its interface (B4.9) | Release names "must be unique across all projects in your organization", chosen by the user (B4.5); the server keeps one release per name and merges same-named ones (B4.41, B4.42) | A separate project and DSN per component, as typical practice (B4.17); the SDK's integrations (B4.11) | A session id, OPTIONAL and client-generated, with the release REQUIRED in its attributes (B4.30, B4.32) |
| C1 Kafka | `client.id` is optional and defaults to `""`, which the producer turns into `producer-` followed by the `transactional.id` if one is set, or by a process-local counter (C1.1 to C1.4); `transactional.id` is optional (C1.23); Kafka Streams' `application.id` is required (C1.25) | The broker assigns a producer id to every new idempotent producer instance, which is the default (C1.7, C1.35, C1.52, C1.53). A second instance with the same `transactional.id` fences the first (C1.11, C1.38). `application.id` "must" be unique; no enforcement was found (C1.24, C1.26) | Kafka Streams derives each internal client's id from the application's (C1.29) | Not exposed (C1.7). Without a `transactional.id`, an idempotent producer gets a fresh producer id at every start, so idempotence holds within a session (C1.8, C1.13); with idempotence turned off, none is requested (C1.53; Inferred); a running producer may be given another when its epoch is exhausted (C1.42, C1.43) |
| C2 Snowplow | `aid`, `p` and `tv` are "Yes" in the protocol's required column, `tna` "No" (C2.3, C2.4, C2.6, C2.19); the Java tracker requires an app id and a namespace (C2.8) | `app_id` is described as a "Unique identifier"; nothing read assigns or checks it (C2.16) | The tracker namespace (C2.5, C2.8) | `sid` is a user's visit, not a process run (C2.17) |
| C3 Segment and RudderStack | A write key, required by Segment's library (C3.1); the library's own name and version (C3.3) | RudderStack's server resolves the source, and its workspace, from the write key on its public event endpoints, or, on its reverse-ETL and replay endpoints under `/internal`, from a source id it checks names an enabled source (C3.5, C3.6, C3.15 to C3.23). Segment's server was not read (Unverified) | The library names the SDK, not a module | A job-run id from the request, carried beside the source the server resolved; its lifetime was not examined (C3.24 to C3.27) |
| C4 OpenLineage | `producer` on every event and `_producer` on every facet, required, naming the integration (C4.4 to C4.6); a job's namespace and name, which the schema requires on a run event and a job event but not on a dataset event (`spec/OpenLineage.json`) | A run id "must" be a UUID, and UUIDv7 is recommended (C4.1, C4.2); a job name "is unique within its namespace", stated, not shown enforced (C4.7) | Separate jobs, linked by a parent run facet (C4.15) | Every run event carries both the run id and the job (C4.25) |
| C5 Mimir and Loki | Nothing about the producer is required; Loki fills in `service_name`, or `unknown_service` (C5.14, C5.15). A tenant header is required in Loki's default, multi-tenant mode (C5.24, C5.25) | The HA tracker's cluster and replica labels are optional and set by the operator; a key-value store elects a leader (C5.3, C5.4, C5.20) | Not addressed | None |
| D1 UUIDv7 | Not a producer's statement: a timestamp and random bits (D1.1) | Randomness, with no coordination; a central registry is NOT RECOMMENDED (D1.6, D1.9) | Not applicable | The format names no host (D1.10) and is to be read as opaque (D1.7) |

**Where names meet, where identity is stated, and a tenant-like key**

| Comparable | Names from several producers kept apart by | Where identity is stated, and who supplies it | Identity and a tenant-like key |
| --- | --- | --- | --- |
| A1 OpenTelemetry | Resource, scope and name together identify a metric stream (A1.31); two writers of one stream are an error state (A1.34) | Once, when the provider is created (A1.16): code over `OTEL_RESOURCE_ATTRIBUTES`, and `OTEL_SERVICE_NAME` over that variable (A1.12, A1.13); the order between environment variables and detectors is not stated in the files read and is read differently by implementers (A1.74); platform detectors are separate packages (A1.15) | No tenant concept; OTEP 4665 names multi-tenancy as a motivation for several Resources (A1.70) |
| A2 Prometheus | The target labels the server attaches (A2.2, A2.7) | The person running the server, through configuration and discovery (A2.11, A2.13) | No tenant in Prometheus; see C5 |
| A3 Datadog | Not examined | Environment variables or orchestrator labels that the Agent reads (A3.3, A3.4) | Not examined |
| A4 statsd | The names producers choose (A4.2); a global prefix added downstream (A4.6) | Nowhere | None |
| B1 Syslog | Registered names or `name@<enterprise number>`; a defined name never changes (B1.13, B1.14, B1.16) | In every message, by the originator; APP-NAME and MSGID may be operator-assigned (B1.6) | None |
| B2 ECS and Beats | `{type}-{dataset}-{namespace}` data streams (B2.17); custom fields nested under a proper name (B2.34) | On every event; `service.name` "normally user given" (B2.1), `agent.*` by the shipper (B2.42), namespace from an agent policy (B2.31) | Apart in fields: `data_stream.namespace` is an "arbitrary grouping" (B2.19, B2.30), not called a tenant, though ECS's own example puts an application name in it (B2.23); ECS also has a separate `organization.*` field set (B2.46) |
| B3 CloudEvents | A reverse-DNS prefix on `type`, a SHOULD (B3.8) | On every event, by the producer; an intermediary that processes an event's meaning may need to be treated as a new source (B3.16, B3.17) | No tenant attribute; a tenant appears inside a `source` path in one example (B3.29) |
| B4 Sentry | A fixed schema; release names prefixed by recommendation (B4.23) | At SDK start-up, stamped on each event (B4.29); the project by the DSN (B4.15) | Two readings (Inferred): apart, with the project as the scope key and release and environment as attributes of the data (B4.19); or coinciding, since a project per component makes the scope key and a component's identity one (B4.17) |
| C1 Kafka | No producer namespace on topic names found (Inferred); Streams prefixes its internal topics (C1.24) | Client configuration | Apart, if the principal is read as the tenant-like key (Inferred): the broker-chosen principal, which Kafka calls the clients' identity, and the client-chosen client id, paired for quotas (C1.5) |
| C2 Snowplow | A schema vendor in each schema URI and in warehouse column and table names (C2.10 to C2.12) | At tracker initialisation, by the application (C2.8) | None in the pages read |
| C3 Segment and RudderStack | Not examined | RudderStack: by its server, from a write key, or on its reverse-ETL and replay endpoints under `/internal` from a source id it checks names an enabled source (C3.4, C3.5, C3.15 to C3.23). Segment: its library requires a write key (C3.1); what its server does with it is Unverified | One credential resolves both source and workspace (C3.6; Inferred) |
| C4 OpenLineage | Dataset names derived from physical location (C4.11); custom facets "must" carry a project prefix (C4.17) | Client configuration, or the parent run (C4.7, C4.14) | None in the specification read |
| C5 Mimir and Loki | Labels within a tenant (Inferred) | The operator, in Prometheus external labels (C5.3; A2.27) | Apart: the tenant in an `X-Scope-OrgID` header, injected by a proxy (C5.1, C5.2, C5.10) |

## A. Telemetry

### A1. OpenTelemetry (semantic-conventions v1.45.0, specification v1.63.0, proto v1.11.1)

The tags were resolved through `gh api .../releases/latest` on 2026-12-04:

- semantic-conventions `v1.45.0`, published 2026-11-02
- opentelemetry-specification `v1.63.0`, published 2026-11-23, which also holds the OTEPs under `oteps/`
- opentelemetry-proto `v1.11.1`, published 2026-09-29

**What it does.**
**What a producer states: the Resource, and three levels of obligation**

- **`service.name`: the one service attribute the SDK MUST provide, with a default.** It is Stable, and `Required` in the `service` entity. The SDK must supply it even when the user does not:

  Source: https://github.com/open-telemetry/semantic-conventions/blob/v1.45.0/docs/resource/service.md, read 2026-12-04 (quoted as A1.1)

  > MUST be the same for all instances of horizontally scaled services. If the value was not specified, SDKs MUST fallback to `unknown_service:` concatenated with the process executable name, e.g. `unknown_service:bash`. If the process executable name is not available, the value MUST be set to `unknown_service`.

  Source: https://github.com/open-telemetry/semantic-conventions/blob/v1.45.0/docs/resource/README.md (quoted as A1.2)

  > These are the attributes which MUST be provided by the SDK
  > as specified in the [Resource SDK specification](https://opentelemetry.io/docs/specs/otel/resource/sdk/#sdk-provided-resource-attributes):
  >
  > - [`service.name`](#service)
  > - [`telemetry.sdk` group](#telemetry-sdk)

  The convention defines a "service" as a component of an application, not the whole application:

  Source: https://github.com/open-telemetry/semantic-conventions/blob/v1.45.0/docs/resource/service.md (quoted as A1.10, A1.3, A1.4)

  > - A `service` is one of the logical, distinct components that make up the
  >   application, e.g. running as a bundle of the instances that run the same
  >   container image for load balancing.

- **`service.instance.id`: Stable, and `Required` in the `service.instance` entity table, but not in the SDK's MUST list (A1.2).** Its stability comes from semconv PR #3253, merged 2026-02-03. Its uniqueness wording is a MUST on the value:

  > MUST be unique for each instance of the same `service.namespace,service.name` pair (in other words
  > `service.namespace,service.name,service.instance.id` triplet MUST be globally unique). The ID helps to
  > distinguish instances of the same service that exist at the same time (e.g. instances of a horizontally scaled
  > service).

  How the value is produced is only RECOMMENDED: a random UUID, or a UUIDv5 over a stable input:

  > Implementations, such as SDKs, are recommended to generate a random Version 1 or Version 4 [RFC
  > 4122](https://www.ietf.org/rfc/rfc4122.txt) UUID, but are free to use an inherent unique ID as the source of
  > this value if stability is desirable. In that case, the ID SHOULD be used as source of a UUID Version 5 and
  > SHOULD use the following UUID as the namespace: `4d63009a-8d0f-11ee-aad7-4c796ed8e320`.

  Three things are kept apart here:
  - **Mandatory:** the uniqueness of the triplet is a MUST on whoever sets the value. Nothing in the files read checks or enforces it; what follows a violation is below, under "Single writer".
  - **Recommended:** generating the value as a UUID.
  - **Presence on a Resource:** not mandatory. The SDK MUST list (A1.2) leaves it out. PR #3222, "Require service.instance.id", was closed unmerged (A1.45). jsuereth (CONTRIBUTOR as fetched) wrote on 2026-02-02 that none of the implementations was then on by default (A1.51). The Python SDK has set it by default since 1.43.0, released 2026-06-24, and still did at 1.45.3 (A1.82, A1.84); the specification's MUST list (A1.2) is unchanged.

  The requirement-level page covers Resource attributes as well as signals, and does not mention entity tables:

  Source: https://github.com/open-telemetry/semantic-conventions/blob/v1.45.0/docs/general/attribute-requirement-level.md (quoted as A1.77)

  > This section applies to Log, Metric, Resource, and Span, and describes
  > requirement levels for attributes defined in semantic conventions.

  The entity data model, whose status is Development, does state a rule for an entity's identifying attributes, and `service.instance.id` is the identifying attribute of `service.instance`: its Role in the entity table is `Identity`. Where more than one observer can report an entity, an observer that cannot obtain all of its identifying attributes MUST NOT report that entity type:

  Source: https://github.com/open-telemetry/opentelemetry-specification/blob/v1.63.0/specification/entities/data-model.md (quoted as A1.78, A1.79)

  > When an entity can be emitted by multiple observers, the following rules apply:

  > * If an observer cannot reliably obtain one or more identifying attributes, it
  >   MUST NOT emit telemetry using that entity type.

  Inferred from A1.78 and A1.79: `Required` in an entity table applies when the entity is reported, and an observer that cannot supply `service.instance.id` may not report a `service.instance` where more than one observer can report one. This is a condition on reporting the entity, not a requirement that an SDK supply the id, which the SDK MUST list (A1.2) still leaves out. The files read do not say whether `service.instance` is such an entity, though the Collector guidance (A1.7) implies that both an SDK and a Collector may set its id.

  The two quotations that follow are from `service.md` again:

  Source: https://github.com/open-telemetry/semantic-conventions/blob/v1.45.0/docs/resource/service.md (quoted as A1.6, A1.8)

- **Per process, not per application.** The worker-thread passage below applies to an application-server worker:

  > For applications running behind an application server (like unicorn), we do not recommend using one identifier
  > for all processes participating in the application. Instead, it's recommended each division (e.g. a worker
  > thread in unicorn) to have its own instance.id.

- **`service.namespace`: Stable (semconv PR #3254, merged 2026-02-02), and `Required` in the `service.namespace` entity.** Its note nonetheless handles a Resource without one, and names are only "expected" to be unique within a namespace:

  > A string value having a meaning that helps to distinguish a group of services, for example the team name that owns a group of services. `service.name` is expected to be unique within the same namespace. If `service.namespace` is not specified in the Resource then `service.name` is expected to be unique for all services that have no explicit namespace defined (so the empty/unspecified namespace is simply one more valid namespace). Zero-length namespace string is assumed equal to unspecified namespace.

- **`service.version`: Stable and `Recommended`.** Its format is "not defined by these conventions" (`docs/resource/service.md`).

- **`deployment.environment.name`: a Stable attribute, `Required` within a `deployment` entity whose status is Development.** It is that entity's identifying attribute: its Role is `Identity` in the page's attribute table. When no entities are present, a Resource's identity is all its attributes (A1.69), so it is part of that too. But it does not change which service a Resource identifies:

  Source: https://github.com/open-telemetry/semantic-conventions/blob/v1.45.0/docs/resource/deployment-environment.md (quoted as A1.9)

  > `deployment.environment.name` does not affect the uniqueness constraints defined through
  > the `service.namespace`, `service.name` and `service.instance.id` resource attributes.
  > This implies that resources carrying the following attribute combinations MUST be
  > considered to be identifying the same service:

  The two combinations it lists are `service.name=frontend` with `production`, and the same name with `staging`.

**Uniqueness and coordination**

- **No registry and no coordination appear in the files read.** Uniqueness comes from random UUIDs, or from a stable platform input hashed into a UUIDv5 (A1.4). The UUID is meant to be opaque, and the platform data under it is treated as confidential:

  Source: https://github.com/open-telemetry/semantic-conventions/blob/v1.45.0/docs/resource/service.md (quoted as A1.5, A1.7)

  > UUIDs are typically recommended, as only an opaque value for the purposes of identifying a service instance is
  > needed. Similar to what can be seen in the man page for the
  > [`/etc/machine-id`](https://www.freedesktop.org/software/systemd/man/latest/machine-id.html) file, the underlying
  > data, such as pod name and namespace should be treated as confidential, being the user's choice to expose it
  > or not via another resource attribute.

- **A Collector should not invent the id unless it can tell the instance unambiguously.** A scraping receiver usually can:

  > It's not recommended for a Collector to set `service.instance.id` if it can't unambiguously determine the
  > service instance that is generating that telemetry. For instance, creating an UUID based on `pod.name` will
  > likely be wrong, as the Collector might not know from which container within that pod the telemetry originated.
  > However, Collectors can set the `service.instance.id` if they can unambiguously determine the service instance
  > for that telemetry. This is typically the case for scraping receivers, as they know the target address and
  > port.

- **The current text says nothing about restarts.** A grep of the fetched semconv service files for "restart", "ephemeral" and "lifetime" found nothing.

  The text in force in 2023, quoted in the proposal linked from PR #3222, did speak to restarts:

  Source: https://docs.google.com/document/d/1BenPf9vsZHCf4JpHWGQBydKZAA4XdH38wuMD7JQnz9A/export?format=txt (quoted as A1.48)

  > It is preferable for the ID to be persistent and stay the same for the lifetime of the service instance, however it is acceptable that the ID is ephemeral and changes during important lifetime events for the service (e.g. service restarts).

  Semconv PR #312 (author jpkrohling, MEMBER; merged 2024-02-23) removed it, from `docs/resource/README.md` and from its YAML source, `model/resource/service_experimental.yaml`. Among the lines its commit deletes from the YAML:

  Source: https://github.com/open-telemetry/semantic-conventions/commit/b825ce1b93c39abd628345d792f4e09ece8d2c63 (read 2026-12-04) (quoted as A1.83)

  > -          and stay the same for the lifetime of the service instance, however it is acceptable that
  > -          the ID is ephemeral and changes during important lifetime events for the service
  > -          (e.g. service restarts).

  The pull request's discussion follows.

  A random UUID per process start changes at every restart. The author of PR #312 (jpkrohling, MEMBER) said so for Kubernetes:

  Source: https://github.com/open-telemetry/semantic-conventions/pull/312#discussion_r1324127126 (quoted as A1.52)

  > And given that the services are ephemeral on Kubernetes, the `service.instance.id` would change
  > >   on each restart, being therefore not different than a completely new UUID per process.

  The second line keeps the `>` that quotes jpkrohling's own proposed text in his comment.

- **In the files read, nothing detects a duplicate claim.** Two producers with the same Resource, Scope and metric name break the single-writer rule. Receivers SHOULD deduplicate (A1.32 to A1.36, below).

  In the Prometheus mapping, a triplet that does not in fact identify the resource yields more than one `target_info` per `job`/`instance`. That is against the rules, and an open issue (#5367, 2026-10-19, krajorama, MEMBER) records it as happening:

  Source: https://github.com/open-telemetry/opentelemetry-specification/issues/5367 (quoted as A1.41, A1.42)

  > This can happen if the resource isn't uniquely identified by the input to `job` and `instance`, that is `service.name`, `service.namespace` and `service.instance.id` are not fully identifying as assumed.

  > The current practice in converters is to emit multiple `target` info metrics, which is against the rules.

  aknuds1 (CONTRIBUTOR):

  Source: https://github.com/open-telemetry/opentelemetry-specification/issues/5367#issuecomment-6266805264 (quoted as A1.43)

  > It is a problem we see in the wild BTW. I saw it in practice just last week.

**A component inside an application: the Instrumentation Scope**

- **The Scope names the unit of software that emits.** It is (name, version, schema_url, attributes), and SHOULD be unique:

  Source: https://github.com/open-telemetry/opentelemetry-specification/blob/v1.63.0/specification/common/instrumentation-scope.md (quoted as A1.19, A1.20)

  > The instrumentation scope is defined by the
  > (name,version,schema_url,attributes) tuple where version, schema_url, and
  > attributes are optional. This tuple SHOULD uniquely identify the logical unit of
  > software that emits the telemetry. A typical approach to ensure uniqueness is to
  > use the fully qualified name of the emitting software unit (e.g. fully qualified library
  > name or fully qualified class name).

  > * Internal application components emitting their own telemetry, relying on
  >   `InstrumentationScope` attributes to differentiate themselves in case multiple
  >   instances of the same type exist.

- **The Scope belongs to the Meter, Tracer or Logger.** It is given when one is obtained (`Get a Meter`), not on each data point or each declaration of an instrument.

  Source: https://github.com/open-telemetry/opentelemetry-specification/blob/v1.63.0/specification/metrics/api.md (quoted as A1.21)

  > If an application or library has built-in OpenTelemetry
  >   instrumentation, both [Instrumented
  >   library](../glossary.md#instrumented-library) and [Instrumentation
  >   library](../glossary.md#instrumentation-library) can refer to the same
  >   library. In that scenario, the `name` denotes a module name or component name
  >   within that library or application.

- **On the wire, one Resource carries a list of Scopes, and each Scope carries its data.** In `opentelemetry/proto/metrics/v1/metrics.proto` at v1.11.1, `ResourceMetrics` holds `Resource resource = 1` and `repeated ScopeMetrics scope_metrics = 2`, and `ScopeMetrics` holds `InstrumentationScope scope = 1` and `repeated Metric metrics = 2` (local `proto-metrics.proto`). When metrics are exported to Prometheus, the Scope becomes labels on every point by default:

  Source: https://github.com/open-telemetry/opentelemetry-specification/blob/v1.63.0/specification/compatibility/prometheus_and_openmetrics.md (quoted as A1.40)

  > Prometheus exporters MUST by default add
  > the scope name as the `otel_scope_name` label,

  An SDK's Prometheus exporter may offer an option to leave those labels out (status Stable):

  Source: https://github.com/open-telemetry/opentelemetry-specification/blob/v1.63.0/specification/metrics/sdk_exporters/prometheus.md (quoted as A1.80)

  > The option MAY be named `scope_info_enabled`, and MUST be `true` by default.

**Names that stay distinct downstream**

- **A metric's identity includes the Resource and the Scope.** Inferred from the definition below: two producers, or two components in one producer, may use the same metric name without their streams colliding.

  Source: https://github.com/open-telemetry/opentelemetry-specification/blob/v1.63.0/specification/metrics/data-model.md (quoted as A1.31, A1.32, A1.33, A1.34, A1.36)

  > identified by:
  >
  > - The originating `Resource` attributes
  > - The instrumentation `Scope` (e.g., instrumentation library name, version)
  > - The metric stream's `name`

  Two differing definitions of one name within one Resource and Scope are a "semantic error". Research 15, C4, covers that; it was not re-quoted here.

- **Single writer.** One stream must have one writer. Two writers is an error state that the receiver SHOULD deduplicate, and the fix is to differentiate the Resource:

  > All metric data streams within OTLP MUST have one logical writer.  This means,
  > conceptually, that any Timeseries created from the Protocol MUST have one
  > originating source of truth.

  > For example, if an SDK implementation fails
  > to find uniquely identifying Resource attributes for a component, then all
  > instances of that component could be reporting metrics as if they are from the
  > same resource.  In this case, metrics will be reported at inconsistent time
  > intervals.  For metrics like cumulative sums, this could cause issues where
  > pairs of points appear to reset the cumulative sum leading to unusable metrics.

  > Multiple writers for a metric stream is considered an error state, or
  > misbehaving system. Receivers SHOULD presume a single writer was intended and
  > eliminate overlap / deduplicate.

  > violations of
  > the Single-Writer principle can be corrected by differentiating the
  > `Resource` used or by ensuring that streams for a given `Resource` and
  > `Attribute` set do not overlap in time.

  Which points survive is left open:

  Source: https://github.com/open-telemetry/opentelemetry-specification/blob/v1.63.0/specification/metrics/data-model.md (quoted as A1.81)

  > When there
  > are overlapping points, receivers SHOULD eliminate points so that there are no
  > overlaps. Which data to select in overlapping cases is not specified.

- **Mapping to Prometheus.** A1.37 and A1.38 sit under "Resource Attributes" in the OTLP-to-Prometheus direction, status Development; A1.40 sits under "Instrumentation Scope", status Stable. The service triplet becomes `job` and `instance` (namespace and name joined with `/`). Missing ids become an empty `instance`. Resource attributes go into one `target_info` per pair:

  Source: https://github.com/open-telemetry/opentelemetry-specification/blob/v1.63.0/specification/compatibility/prometheus_and_openmetrics.md (quoted as A1.37, A1.38, A1.39)

  > In OpenTelemetry
  > semantic conventions, the `service.name`, `service.namespace`, and
  > `service.instance.id` triplet is
  > [required to be unique](https://github.com/open-telemetry/semantic-conventions/blob/main/docs/resource/README.md#service),
  > which makes them good candidates to use to construct `job` and `instance`. In
  > the collector Prometheus exporters, the `service.name` and `service.namespace`
  > attributes MUST be combined as `<service.namespace>/<service.name>`, or
  > `<service.name>` if namespace is empty, to form the `job` metric label.  The
  > `service.instance.id` attribute, if present, MUST be converted to the
  > `instance` label; otherwise, `instance` should be added with an empty value.

  > There MUST be at most one
  > `target` info metric exported for each unique combination of `job` and `instance`.

  In the other direction ("Scraping metrics (pull)", status Development), scraped Prometheus data gets `service.instance.id` from the scraper's `instance` label unless `target_info` supplies one:

  > For each `job` and `instance` pair, if the `target` info metric with that `job`
  > and `instance` has a `service.instance.id` label, the `service.instance.id`
  > attribute of the resource created for that pair MUST be set to that label's
  > value. Otherwise, it MUST be set to the value of the `instance` label.

**Where identity is stated, and who supplies it**

- **Once, when the provider is built, and fixed for its lifetime:**

  Source: https://github.com/open-telemetry/opentelemetry-specification/blob/v1.63.0/specification/resource/sdk.md (quoted as A1.16, A1.12)

  > When used with distributed tracing, a resource can be associated with the
  > [TracerProvider](../trace/api.md#tracerprovider) when the TracerProvider is created.
  > That association cannot be changed later.

- **Sources, by precedence:**

  - Code and user configuration override `OTEL_RESOURCE_ATTRIBUTES` (A1.12).
  - `OTEL_SERVICE_NAME` overrides `service.name` in `OTEL_RESOURCE_ATTRIBUTES` (A1.13).
  - Platform detectors live outside the SDK (A1.15).
  - The built-in `service` detector populates both ids (A1.14).

  > The SDK MUST extract information from the `OTEL_RESOURCE_ATTRIBUTES` environment
  > variable and [merge](#merge) this, as the secondary resource, with any resource
  > information provided by the user, i.e. the user provided resource information
  > has higher priority.

  Source: https://github.com/open-telemetry/opentelemetry-specification/blob/v1.63.0/specification/configuration/sdk-environment-variables.md (quoted as A1.13)

  > If `service.name` is also provided in `OTEL_RESOURCE_ATTRIBUTES`, then `OTEL_SERVICE_NAME` takes precedence.

  Source: https://github.com/open-telemetry/opentelemetry-specification/blob/v1.63.0/specification/resource/sdk.md (quoted as A1.14, A1.15)

  > Populates [`service.name`](https://github.com/open-telemetry/semantic-conventions/blob/main/docs/registry/attributes/service.md#service-name)
  >   from the [OTEL_SERVICE_NAME](../configuration/sdk-environment-variables.md#general-sdk-configuration)
  >   environment variable and SHOULD fall back to language- or platform-specific
  >   sources (for example `spring.application.name`, a JAR manifest, or a
  >   Composer/package manifest, at the discretion of the specific SDK); populates `service.instance.id`
  >   as [defined here](https://github.com/open-telemetry/semantic-conventions/blob/main/docs/registry/attributes/service.md#service-attributes).

  > Custom resource detectors related to generic platforms (e.g. Docker, Kubernetes)
  > or vendor specific environments (e.g. EKS, AKS, GKE) MUST be implemented as
  > packages separate from the SDK.

  A1.14 sits under "Resource detector name", whose status is Development. The `service` detector's text says "populates", with no MUST or SHOULD. The files read do not say whether the detector runs by default.

- **The Resource describes the observed source, not the agent that sends.** This is from the Resource Data Model page, whose status is Development:

  Source: https://github.com/open-telemetry/opentelemetry-specification/blob/v1.63.0/specification/resource/data-model.md (quoted as A1.17)

  > It is defined by a set of Attributes that identify the source of the telemetry,
  > rather than the component that technically produces it (like an
  > auto-instrumentation agent).

- **Collector-side enrichment is a lead only, not read.** Candidates are the Collector's `resourcedetection` processor (linked in a PR #312 comment) and `k8sattributes`. The semconv text allows a Collector to set the id only when it can do so unambiguously (A1.7).

**Tying a run to a producer**

- OpenTelemetry has no run or session id tied to a producer in the files read. Inferred: a `service.instance.id` generated as a random UUID at SDK start (A1.4) behaves as a per-process-lifetime id. It changes at every restart (A1.52), and is opaque by design (A1.5).

- **What a consumer can tell from the id alone.** Nothing, by design; the rest travels beside it. The semconv how-to describes the alternative of a bare UUID with attributes sent on a side channel, and its cost:

  Source: https://github.com/open-telemetry/semantic-conventions/blob/v1.45.0/docs/how-to-write-conventions/resource-and-entities.md (quoted as A1.73)

  > For example, in the extreme, OpenTelemetry could synthesize a UUID for
  > every system which produces telemetry. All identifying attributes for
  > Resource and Entity could be sent via a side channel with known
  > relationships to this UUID. While this would optimize the runtime
  > generation and sending of telemetry, it comes at the cost of downstream
  > storage systems needing to join data back together either at ingestion
  > time or query time.

**Identity beside a tenant-like key**

- **No tenant concept in the files grepped.** "tenant" does not occur in the fetched semconv service, deployment and resource pages, the spec's resource, metrics, scope, entity, Prometheus-compatibility and exporter pages, or `resource.proto` and `common.proto` from proto v1.11.1.

- **The only mention is OTEP 4665** (in `oteps/entities/` at v1.63.0). It names multi-tenancy as a motivation for allowing several Resources per SDK. Inferred: a tenant would then be told apart by Resource.

  Source: https://github.com/open-telemetry/opentelemetry-specification/blob/v1.63.0/oteps/entities/4665-multiple-resource-in-sdk.md (quoted as A1.70, A1.71)

  > - Providing true multi-tenant capabilities, where, e.g. metrics about one tenant
  >   will be implicitly separated from metrics about another tenant.

  > Additionally, today when reporting data from one "process" about multiple resources, the only recourse available is to instantiate
  > multiple SDKs and define different resources in each SDK.

- **The exporter carries generic headers,** which is where Mimir and Loki take a tenant (C5.1, C5.10). Inferred: a backend that takes its tenant from a header receives it apart from the Resource. The files read do not say that OpenTelemetry keeps a tenant out of the Resource, and OTEP 4665's motivation (A1.70) points towards a tenant told apart by Resource.

  Source: https://github.com/open-telemetry/opentelemetry-specification/blob/v1.63.0/specification/protocol/exporter.md (quoted as A1.72)

  > - **Headers**: Key-value pairs to be used as headers associated with gRPC or HTTP requests.

**Entities (Development): identifying and descriptive attributes**

- **Resource identity changes once entities are present:**

  Source: https://github.com/open-telemetry/opentelemetry-specification/blob/v1.63.0/specification/resource/sdk.md (quoted as A1.69)

  > When entities are present, Resource identity is determined by the
  > collection of all attributes whose keys are NOT found in any entity's
  > descriptive attribute keys. When no entities are present, Resource identity is
  > the collection of all attributes (both keys and values), preserving backwards
  > compatibility.

- **Identity should be repeatable by any observer, without assuming a registry:**

  Source: https://github.com/open-telemetry/opentelemetry-specification/blob/v1.63.0/specification/entities/data-model.md (quoted as A1.66, A1.67)

  > The identifying attributes for entity SHOULD be values that can be repeatably
  > obtained by observers of that entity.

  > While many successful systems rely on pushing down
  > > identity from a central registry or knowledge store, OpenTelemetry must
  > > support all possible scenarios.

  The `>` markers in A1.67 are from the source, a TIP block.

**Stated why.**
**Resource and detectors**

- The authors (spec text, A1.11): resources are a first-class concept so that discovering resource information is decoupled from exporters.

  Source: https://github.com/open-telemetry/opentelemetry-specification/blob/v1.63.0/specification/resource/sdk.md (quoted as A1.11)

  > The primary purpose of resources as a first-class concept in the SDK is
  > decoupling of discovery of resource information from exporters. This allows for
  > independent development and easy customization for users that need to integrate
  > with closed source environments.

- OTEP 0111 (accepted, in `oteps/`): detection exists so users need not configure resource information by hand.

  Source: https://github.com/open-telemetry/opentelemetry-specification/blob/v1.63.0/oteps/0111-auto-resource-detection.md (quoted as A1.18)

  > In addition to this, it would be useful to have a mechanism
  > to automatically detect resource information from the host (e.g. from an
  > environment variable or from AWS, GCP, etc metadata) and apply this to all kinds
  > of telemetry. This will in many cases prevent users from having to manually
  > configure resource information.

**`service.instance.id`**

- **Why it matters.** Its proponent: issue #311, open since 2023-09-12, jpkrohling, MEMBER.

  Source: https://github.com/open-telemetry/semantic-conventions/issues/311 (quoted as A1.50)

  > While having a good quality `service.instance.id` is nice to have for traces, it is crucial for metrics, as it's hard to tell metrics apart based on their origin without this kind of information.

  The PR #3222 proposal (linked as its rationale by jsuereth, CONTRIBUTOR as fetched):

  Source: https://docs.google.com/document/d/1BenPf9vsZHCf4JpHWGQBydKZAA4XdH38wuMD7JQnz9A/export?format=txt (quoted as A1.49)

  > In general, we see Prometheus acknowledge the issue of push vs. pull identity.  For OpenTelemetry this is compounded by signal correlation where identity should, ideally, work across data stores regardless of which type of signal was ingested.

- **Why a UUID, and why hashed.** PR #312 review, jpkrohling, MEMBER:

  Source: https://github.com/open-telemetry/semantic-conventions/pull/312#discussion_r1323197144 (quoted as A1.58)

  > Given that we don't need those values in clear text, and users would obtain them that way if they so wish, I believe they should be used in a non-reversible algorithm.

  jack-berg (MEMBER) asked for "a very dumb algorithm" because which attributes identify a telemetry source was still open:

  Source: https://github.com/open-telemetry/semantic-conventions/pull/312#issuecomment-1941765878 (quoted as A1.53)

  > Use `service.instance.id` if provided by the user or the `OTEL_RESOURCE_ATTRIBUTES` environment variable. Else, generate a uuid.

- **Why in the SDK and not the Collector.** tigrannajaryan (MEMBER) proposed:

  Source: https://github.com/open-telemetry/semantic-conventions/pull/312#issuecomment-1941821994 (quoted as A1.55)

  > Make SDK dumb and Collector responsible for smartness.

  jsuereth (CONTRIBUTOR as fetched) answered, and tigrannajaryan then agreed (comment 1954935827, not quoted):

  Source: https://github.com/open-telemetry/semantic-conventions/pull/312#issuecomment-1954206785 (quoted as A1.56)

  > I think `service` and `service.instance.id` are the purview of the SDK.  The collector can *augment* or refine that ID, but we need a baseline.   We *cannot* assume an OpenTelemetry collector in every OTEL deployment, nor have we ever made decisions before which require a collector.

- **The history of "mandatory".** jmacd (MEMBER), the author of OTLP PR #219, withdrew an idempotency key in 2020 "after we specify a mandatory `service.instance.id`" (A1.44). The mandatory id was proposed later, in PR #3222 (A1.45), and not adopted. See Costs and dissent.

  Source: https://github.com/open-telemetry/opentelemetry-proto/pull/219#issuecomment-749974433 (quoted as A1.44)

  > Further investigation into the Metrics part of OTLP leads me to think this is not needed after we specify a mandatory `service.instance.id` resource combined with timestamps in each data point.

**Scope**

- **OTEP 0016 (named Tracers and Meters):** so that data can be attributed to, and controlled by, the library that produced it.

  Source: https://github.com/open-telemetry/opentelemetry-specification/blob/v1.63.0/oteps/0016-named-tracers.md (quoted as A1.22, A1.23, A1.24)

  > If an instrumentation library hasn't implemented [semantic conventions](https://github.com/open-telemetry/opentelemetry-specification/blob/main/specification/overview.md#semantic-conventions) correctly or those conventions change over time, it's currently hard to interpret and sanitize data produced by it selectively. The produced Spans or Metrics cannot later be associated with the library which reported them, either in the processing pipeline or the backend.

  > For an operator of an application using OpenTelemetry, there is currently no way to influence the amount of data produced by instrumentation libraries.

  > Since Tracer and Meter names describe the libraries which use those Tracers and Meters, their names should be defined in a way that makes them as unique as possible.

- **OTEP 0083 (InstrumentationLibrary in the data model):**

  Source: https://github.com/open-telemetry/opentelemetry-specification/blob/v1.63.0/oteps/0083-component.md (quoted as A1.25)

  > The main motivation for this is to better model telemetry coming from different
  > instrumentation libraries inside an Application (`Resource`).

- **From "library" to "scope".** Issue #2203 (tigrannajaryan, MEMBER):

  Source: https://github.com/open-telemetry/opentelemetry-specification/issues/2203 (quoted as A1.26)

  > While discussing the issue during the spec SIG meeting we came to a conclusion that the intent for "instrumentation library" was actually to have an "instrumentation scope".

  PR #2276 (merged 2022-02-15) widened the meaning by rewording rather than renaming (A1.29). proto PR #362 (merged 2022-03-09) renamed the message, without changing the wire format.

  Source: https://github.com/open-telemetry/opentelemetry-specification/pull/2276 (quoted as A1.29)

  > Instead of renaming instrumentation library to instrumentation scope everywhere
  > this PR suggests targetted editing of wording of the Trace/Meter obtaining API
  > to allow not just instrumentation library but other instrumentation scopes to be
  > used as a parameter.

- **OTEP 0201 (Scope attributes):** to route data from different domains differently.

  Source: https://github.com/open-telemetry/opentelemetry-specification/blob/v1.63.0/oteps/0201-scope-attributes.md (quoted as A1.30)

  > Add support for differentiating the type of data emitted from the scopes that belong
  >     to different data domains, e.g. profiling data emitted as log records or client-side
  >     data emitted as log records needs to be differentiated so that it can be easily
  >     routed and processed differently in the backends.

**Single writer (spec text)**

Source: https://github.com/open-telemetry/opentelemetry-specification/blob/v1.63.0/specification/metrics/data-model.md (quoted as A1.35)

> For OTLP, the Single-Writer principle grants a way to reason over error
> scenarios and take corrective actions.  Additionally, it ensures that
> well-behaved systems can perform metric stream manipulation without undesired
> degradation or loss of visibility.

**Entities (OTEPs 0256 and 0264)**

- OTEP 0256's design principles favour meaningful, long-lived ids. They assume identity may have to be assembled from several participants:

  Source: https://github.com/open-telemetry/opentelemetry-specification/blob/v1.63.0/oteps/entities/0256-entities-data-model.md (quoted as A1.62, A1.63, A1.64)

  > Meaningful (especially human-readable) IDs are more valuable than random-generated IDs.
  >   Long-lived IDs that survive state changes (e.g. entity restarts) are more valuable than
  >   short-lived, ephemeral IDs.

  > We cannot make an assumption that the entirety of information that is necessary for
  >   global identification of an entity is available at once, in one place. This knowledge
  >   may be distributed across multiple participants and needs to be combined to form an
  >   identifier that is globally unique.

  > The GID of an entity is globally unique, in the sense that for the entire set of entities
  > in a particular telemetry store no 2 entities exist that have the same GID value.

- OTEP 0264, on metric cardinality:

  Source: https://github.com/open-telemetry/opentelemetry-specification/blob/v1.63.0/oteps/entities/0264-resource-and-entities.md (quoted as A1.65)

  > By directly modeling entity lifetimes, we guarantee that identity changes in Resource ONLY occur when source of telemetry changes.  This solves unintended metric cardinality problems

**Inferred why.**
- Inferred: metric identity includes the Resource because OTLP pushes from many SDKs to one place, with no scraper attaching an identity. Each stream must therefore carry its producer to satisfy the single writer. This is consistent with A1.33 and A1.49, but no author states it as the reason for A1.31.
- Inferred: `service.instance.id` is not mandatory, though described as crucial (A1.50), because PR #3222 lapsed before its reviewers' objections were answered. They objected that ease of generation is not reason enough to require it (A1.46), that an IP is not unique with stacked containers (A1.47), and that SDKs would need time to adopt the rule and gather feedback before it could be called stable (A1.75). Its author said he would add more justification (A1.76), and the pull request was then closed as inactive (A1.45). No decision in the sources read states the reason.

**Constraints behind the choice.**
- **Deployment model.** An SDK per process, pushing to an optional Collector (A1.56) or straight to a backend. A Collector may sit behind a load balancer (research 12, C7, PR #219).
- **Guarantees.** None that ids are unique. Uniqueness is an obligation on the producer (A1.3), and a breach is a "misbehaving system" (A1.34).
- **Failure model.** A Resource that does not tell producers apart makes several writers look like one, and cumulative sums then appear to reset (A1.33, A1.34). A random id per start gives a new identity after every crash, at a cost in time series (A1.54, A1.57). An idempotency key for OTLP was withdrawn in 2020 in expectation of a mandatory `service.instance.id` (A1.44), which was not adopted (A1.45).
- **Platforms.** Many languages (11, per tigrannajaryan in A1.55's thread), Kubernetes pods with several containers, application servers with workers (A1.6), and serverless or shared-nothing runtimes (A1.59).
- **History.** Most resource attributes were inherited from OpenCensus (semconv `docs/resource/README.md`). Scope grew out of "named tracers" (OTEP 0016) and InstrumentationLibrary (OTEP 0083). Entities are in Development; `resource/sdk.md` marks the `Entities` parameter of Resource creation as Development since 1.60.0.

**Costs and dissent.**
- **A required id was proposed and not adopted.** PR #3222 (jsuereth, CONTRIBUTOR as fetched) listed among its changes:

  Source: https://github.com/open-telemetry/opentelemetry-specification/pull/3222 (quoted as A1.45)

  > - Mark `service.instance.id` as required by SDKs

  It was closed unmerged as stale. Its follow-up, issue #311, is still open; a 2026-02-02 comment there (jsuereth):

  Source: https://github.com/open-telemetry/semantic-conventions/issues/311#issuecomment-3835358888 (quoted as A1.51)

  > We have implementations for `service.instance.id` in a few places.  None of them are on-by-default.

  That changed in one SDK after the comment. The Python SDK's pull request #5259, merged 2026-06-11, added a detector that sets `service.instance.id`, and made it one of the detectors used by default; its CHANGELOG lists it under 1.43.0, dated 2026-06-24. The detector makes one random UUID per process, and a new one after a fork:

  Source: https://github.com/open-telemetry/opentelemetry-python/blob/v1.43.0/opentelemetry-sdk/src/opentelemetry/sdk/resources/__init__.py (read 2026-12-04) (quoted as A1.82)

  > Detects service.instance.id as a random UUID v4.

  > "service_instance" (ServiceInstanceIdResourceDetector) and "otel"
  > (OTELResourceDetector) are always appended as defaults.

  It is still a default at 1.45.3, the latest release on 2026-12-04 (published 2026-12-01):

  Source: https://github.com/open-telemetry/opentelemetry-python/blob/v1.45.3/opentelemetry-sdk/src/opentelemetry/sdk/resources/__init__.py (read 2026-12-04) (quoted as A1.84)

  > "service_instance" (ServiceInstanceIdResourceDetector) is prepended unless
  > it is explicitly configured.

  Whether other language SDKs have changed their defaults since 2026-02-02 was not checked (Unverified).

  Review dissent on PR #3222 from Oberon00 (MEMBER) and yurishkuro (MEMBER):

  Source: https://github.com/open-telemetry/opentelemetry-specification/pull/3222#discussion_r1157377862 (quoted as A1.46)

  > I don't think this should be required. I understand that generating the ID can be done in an easy way and built into the SDK, but that is not enough of an argument to make this a required attribute IMHO.

  Source: https://github.com/open-telemetry/opentelemetry-specification/pull/3222#discussion_r1113169333 (quoted as A1.47)

  > Not to mention that with stacking of containers, the IP clearly does not meet the uniqueness requirement.

  arminru (MEMBER), on adoption:

  Source: https://github.com/open-telemetry/opentelemetry-specification/pull/3222#discussion_r1112953077, read 2026-12-04 (quoted as A1.75)

  > If we would merge any requirement like this, we will need to allow for plenty of time for our SDKs to adopt the change and gather feedback on how this works in practice before being able to call it stable.

  The pull request's author (jsuereth, CONTRIBUTOR as fetched), replying to A1.46:

  Source: https://github.com/open-telemetry/opentelemetry-specification/pull/3222#discussion_r1158652733 (quoted as A1.76)

  > Give me a few days to retweak thewording and add more justification on WHY we need this.

- **A new UUID at every restart has known costs.** jpkrohling (MEMBER) on crash loops, and on the version that was merged:

  Source: https://github.com/open-telemetry/semantic-conventions/pull/312#issuecomment-1943301859 (quoted as A1.54)

  > One use-case for wanting a stable UUID upon restart is when an application has periodic restarts (crash loop back off) while still generating telemetry before the crash (a bootstrap trace, some metrics, ...). Being certain that specific data points are coming from the same service would help debug problems here, without overwhelming metrics backends like Prometheus with a new ID for every crash.

  Source: https://github.com/open-telemetry/semantic-conventions/pull/312#issuecomment-1943834012 (quoted as A1.57)

  > I believe this last proposal covers pretty much all the use-cases we had, except that it might end up causing more time-series to be created than necessary (crash loop case), but we can tweak for this kind of use-case later.

  OTEP 0256's principle (A1.62) prefers long-lived ids over ephemeral ones, which is a tension with the random-UUID recommendation (A1.4). Inferred: the tension is not resolved in the files read; OTEP 0264 leaves the choice of entity identity to follow-up work.

- **Per-request runtimes.** PR #4570 (brettmc, CONTRIBUTOR; closed unmerged as stale, 2025-07-23) asked to relax the detector:

  Source: https://github.com/open-telemetry/opentelemetry-specification/pull/4570 (quoted as A1.59)

  > some runtimes (notably those frequently used for PHP) use a shared-nothing approach. This leads to a new instance id for each request

  jack-berg (MEMBER):

  Source: https://github.com/open-telemetry/opentelemetry-specification/pull/4570#issuecomment-3008925842 (quoted as A1.60)

  > I think its a good default for SDKs to include a `service.instance.id`, and after lengthy discussions we determined that the best value we can do for this is a UUID. To me, the serverless is the exception to the rule, and users (and us via whatever examples they are following) should set an alternative stable `service.instance.id` value.

  dyladan (MEMBER):

  Source: https://github.com/open-telemetry/opentelemetry-specification/pull/4570#issuecomment-3008709432 (quoted as A1.61)

  > Seems to me that rather than unpopulating service instance id, this raises the question of what a service instance is.

- **The id is hard to observe consistently from inside and outside the process:**

  Source: https://github.com/open-telemetry/semantic-conventions/blob/v1.45.0/docs/how-to-write-conventions/resource-and-entities.md (quoted as A1.68)

  > For example, `service.instance.id` can be problematic to detect from outside
  > an SDK and inside an SDK consistently.

- **The rename to "scope" was resisted.** dyladan (MEMBER) wanted the instrumenting library kept distinct from the instrumented target:

  Source: https://github.com/open-telemetry/opentelemetry-specification/issues/2203#issuecomment-988005418 (quoted as A1.27)

  > The instrumentation library is the library which is performing the instrumentation itself, not the target of the instrumentation.

  A project-wide rename was abandoned at first. tigrannajaryan (MEMBER), who had opened the issue:

  Source: https://github.com/open-telemetry/opentelemetry-specification/issues/2203#issuecomment-988107345 (quoted as A1.28)

  > Multiple SDKs reported that this would be a breaking change. We cannot move forward with this.

- **Collisions in the Prometheus mapping are open** (issue #5367, A1.41 to A1.43).

- **The precedence between `OTEL_RESOURCE_ATTRIBUTES` and detectors is read differently by implementers.** In PR #4570, brettmc (CONTRIBUTOR) set out his reading of the order; tsloughter (MEMBER):

  Source: https://github.com/open-telemetry/opentelemetry-specification/pull/4570#issuecomment-3036987356 (quoted as A1.74)

  > The explanation of priority between this and the detectors is not clear as far as I can tell.

**Areas this comparable does not speak to.**
- A run or session id distinct from the instance id (see "Tying a run").
- A tenant beside the producer's identity, beyond OTEP 4665's motivation.
- What happens when two producers define one metric name differently, as distinct from two writers of one stream. That is the semantic-error rules, in research 15, C4; not re-checked here.

### A2. Prometheus (prometheus v3.16.0, prometheus/docs at 9124693, pushgateway v1.11.4)

The pins:

- `prometheus/prometheus` `v3.16.0`, published 2026-11-05
- `prometheus/docs` has no releases. It is pinned to the `main` commit `9124693ff7c4fbd447c53af355dfd7c224a8f7c0` of 2026-11-30.
- `prometheus/pushgateway` `v1.11.4`, published 2026-10-08

The docs are the Prometheus project's own documentation. Individual authors were not traced.

**What it does.**
**What a producer states**

- **Nothing mandatory about itself.** The server attaches `job` and `instance` at scrape time, from its own configuration and service discovery:

  Source: https://github.com/prometheus/docs/blob/9124693ff7c4fbd447c53af355dfd7c224a8f7c0/docs/concepts/jobs_instances.md, read 2026-12-04 (quoted as A2.1, A2.2, A2.3)

  > In Prometheus terms, an endpoint you can scrape is called an _instance_,
  > usually corresponding to a single process. A collection of instances with the same purpose, a process replicated for scalability or reliability for example, is called a _job_.

  > When Prometheus scrapes a target, it attaches some labels automatically to the
  > scraped time series which serve to identify the scraped target:
  >
  > * `job`: The configured job name that the target belongs to.
  > * `instance`: The `<host>:<port>` part of the target's URL that was scraped.

- **The server records each producer's health per scrape:**

  > * `up{job="<job-name>", instance="<instance-id>"}`: `1` if the instance is
  >    healthy, i.e. reachable, or `0` if the scrape failed.

**Uniqueness and coordination**

- **A series is identified by its name and labels:**

  Source: https://github.com/prometheus/docs/blob/9124693ff7c4fbd447c53af355dfd7c224a8f7c0/docs/concepts/data_model.md (quoted as A2.7)

  > Every time series is uniquely identified by its metric name and optional key-value pairs called labels.

- **`job` comes from the operator's configuration.** The configuration's `job_name` "must" be unique (lower case in the source; it is a configuration rule, not a rule on the label):

  Source: https://github.com/prometheus/prometheus/blob/v3.16.0/docs/configuration/configuration.md (quoted as A2.6)

  > Where `<job_name>` must be unique across all scrape configurations.

  The server checks it: a configuration that repeats a `job_name` fails to load.

  Source: https://github.com/prometheus/prometheus/blob/v3.16.0/config/config.go, read 2026-12-04 (quoted as A2.30)

  > return fmt.Errorf("found multiple scrape configs with job name %q", scfg.JobName)

- **`instance` is the scraped address, unless relabelling sets it.** The address is the default, used when relabelling leaves `instance` unset:

  Source: https://github.com/prometheus/prometheus/blob/v3.16.0/docs/configuration/configuration.md (quoted as A2.31)

  > After relabeling, the `instance` label is set to the value of `__address__` by default if
  > it was not set during relabeling.

  Inferred: by default it is unique as long as addresses are, and it does not change when the process restarts at the same address. No registry and no generated id are involved. What happens when two targets end up with the same label set after relabelling was not checked (Unverified).

- **A producer's own `job` or `instance` label conflicts with the server's.** By default the server wins, and the producer's labels are renamed:

  Source: https://github.com/prometheus/prometheus/blob/v3.16.0/docs/configuration/configuration.md (quoted as A2.4, A2.5)

  > # If honor_labels is set to "true", label conflicts are resolved by keeping label
  > # values from the scraped data and ignoring the conflicting server-side labels.
  > #
  > # If honor_labels is set to "false", label conflicts are resolved by renaming
  > # conflicting labels in the scraped data to "exported_<original-label>" (for
  > # example "exported_instance", "exported_job") and then attaching server-side
  > # labels.

  > # Setting honor_labels to "true" is useful for use cases such as federation and
  > # scraping the Pushgateway, where all labels specified in the target should be
  > # preserved.

**A component inside an application**

- **By metric-name prefix (SHOULD, in a style guide that is "not required"),** and by labels inside a library:

  Source: https://github.com/prometheus/docs/blob/9124693ff7c4fbd447c53af355dfd7c224a8f7c0/docs/practices/naming.md (quoted as A2.8, A2.9)

  > ...SHOULD have a (single-word) application prefix relevant to the domain the
  >   metric belongs to. The prefix is sometimes referred to as `namespace` by
  >   client libraries. For metrics specific to an application, the prefix is
  >   usually the application name itself. Sometimes, however, metrics are more
  >   generic, like standardized metrics exported by client libraries.

  > The metric and label conventions presented in this document are not required
  > for using Prometheus, but can serve as both a style-guide and a collection of
  > best practices.

  Source: https://github.com/prometheus/docs/blob/9124693ff7c4fbd447c53af355dfd7c224a8f7c0/docs/practices/instrumentation.md (quoted as A2.15)

  > A library may be used by multiple independent parts of an application against
  > different resources, so take care to distinguish uses with labels where
  > appropriate.

  No scope is carried: the component lives in the metric name. Within one process, the client registry refuses a conflicting name; research 23, A1, covers that for `client_golang` and it was not re-checked here.

**Names that stay distinct downstream**

- Names from different producers are kept apart by the target labels the server attaches (A2.2), not by the name. Inferred from A2.7 with A2.2: two applications exposing the same metric name produce different series because their `job` and `instance` differ.
- The naming guide gives collisions as a reason for unit suffixes:

  Source: https://github.com/prometheus/docs/blob/9124693ff7c4fbd447c53af355dfd7c224a8f7c0/docs/practices/naming.md (quoted as A2.10)

  > **Metric collisions**: With growing adoption and metric changes over time, there are cases where lack
  > of unit and type information in the metric name will cause certain series to collide (e.g. `process_cpu` for seconds and milliseconds).

**Where identity is stated, and who supplies it**

- **The platform supplies it** (the Prometheus server, from its configuration and service discovery), not the application (A2.11 to A2.13 below).
- **When Prometheus talks to other systems,** the server identifies itself with `external_labels`:

  Source: https://github.com/prometheus/prometheus/blob/v3.16.0/docs/configuration/configuration.md (quoted as A2.27)

  > # The labels to add to any time series or alerts when communicating with
  >   # external systems (federation, remote storage, Alertmanager).

  In federation, the downstream server keeps the upstream's labels:

  Source: https://github.com/prometheus/prometheus/blob/v3.16.0/docs/federation.md (quoted as A2.28)

  > while also enabling the `honor_labels` scrape option (to not overwrite any
  > labels exposed by the source server)

**The Pushgateway: where a producer does name itself**

- **A push names a group, and `job` is mandatory in it:**

  Source: https://github.com/prometheus/pushgateway/blob/v1.11.4/README.md (quoted as A2.21, A2.22, A2.23, A2.24, A2.25)

  > Pushed metrics are managed in groups, identified by a grouping key of any
  > number of labels, of which the first must be the `job` label.

- **Two pushers to one group: the last push replaces.** All of the group with `PUT`; the same-named metrics with `POST`. Inferred: two pushers sharing a grouping key overwrite each other silently.

  > `PUT` is used to push a group of metrics. All metrics with the
  > grouping key specified in the URL are replaced by the metrics pushed
  > with `PUT`.

  > `POST` works exactly like the `PUT` method but only metrics with the
  > same name as the newly pushed metrics are replaced (among those with
  > the same grouping key).

- **Two definitions of one name across groups are refused:**

  > Metrics of the same name must have
  > the same type, even if they are pushed to different groups, and there must be
  > no duplicates, i.e. metrics with the same name and the exact same label
  > pairs. Pushes that would lead to inconsistencies are rejected with status
  > code 400.

  The operator can turn that check off at push time. The same check still runs at every scrape, which then fails for as long as the inconsistent metrics are stored:

  Source: https://github.com/prometheus/pushgateway/blob/v1.11.4/README.md (quoted as A2.32)

  > `--push.disable-consistency-check`, which saves the cost of the consistency
  > check during a push but allows pushing inconsistent metrics. The check will
  > still happen during a scrape, thereby failing all scrapes for as long as
  > inconsistent metrics are stored on the Pushgateway.

- **A push without `instance` is exported with an empty one,** so the server attaches none:

  > Therefore, if a metric is pushed to the Pushgateway without an instance
  > label (and without instance label in the grouping key, see below), the
  > Pushgateway will export it with an empty instance label (`{instance=""}`),
  > which is equivalent to having no `instance` label at all but prevents the
  > server from attaching one.

**Tying a run to a producer**

- No run or session id. The Pushgateway records only `push_time_seconds` per group (README). Inferred: a restart at the same address continues the same series, so the series identity does not reveal a restart.

**Identity beside a tenant-like key**

- The Prometheus server has no tenant in the docs read. For a multi-tenant store downstream, see C5.

**Stated why.**
- **Target labels belong to whoever runs the server, not to the application.** From the Prometheus project's guide for exporter writers:

  Source: https://github.com/prometheus/docs/blob/9124693ff7c4fbd447c53af355dfd7c224a8f7c0/docs/instrumenting/writing_exporters.md (quoted as A2.12, A2.11, A2.13, A2.14)

  > If you ever find yourself wanting to apply the same label to all of your
  > metrics, stop.

  > The second case is when a label is really a target label. These are
  > things like region, cluster names, and so on, that come from your
  > infrastructure setup rather than the application itself. It’s not for an
  > application to say where it fits in your label taxonomy, that’s for the
  > person running the Prometheus server to configure and different people
  > monitoring the same application may give it different names.

  > The theory behind this is that for direct instrumentation this is what
  > you’d be doing, and we’re trying to get as close to that as we can in
  > other layouts.  This means that all service discovery is done in
  > Prometheus, not in exporters.

  > You should also try where possible to avoid names that are likely to
  > clash with target labels, such as `region`, `zone`, `cluster`,

- **Pull, stated modestly** (FAQ):

  Source: https://github.com/prometheus/docs/blob/9124693ff7c4fbd447c53af355dfd7c224a8f7c0/docs/introduction/faq.md (quoted as A2.16, A2.17)

  > * You can more easily and reliably tell if a target is down.

  > Overall, we believe that pulling is slightly better than pushing, but it should
  > not be considered a major point when considering a monitoring system.

- **Why a pushed instance label is discouraged:** push loses `up`, and the gateway's lifecycle is not the producer's.

  Source: https://github.com/prometheus/docs/blob/9124693ff7c4fbd447c53af355dfd7c224a8f7c0/docs/practices/pushing.md (quoted as A2.18, A2.19, A2.20)

  > * You lose Prometheus's automatic instance health monitoring via the `up`
  >   metric (generated on every scrape).

  > This is because the lifecycle
  > of the Pushgateway as a metrics cache is fundamentally separate from the
  > lifecycle of the processes that push metrics to it.

  > Such a job's metrics should not include a machine or instance label to decouple
  > the lifecycle of specific machines or instances from the pushed metrics.

- **`honor_labels`:** for federation and the Pushgateway, where the labels in the target should be preserved (A2.5).

- **Why `job` is required in the Pushgateway grouping key: No stated rationale found.** Looked in the README at v1.11.4, and in a search of `prometheus/pushgateway` issues for "job label mandatory OR required".

**Inferred why.**
- Inferred: identity attached by the scraper is uniform across producers and needs no cooperation from them. A producer cannot mislabel itself (A2.4, default `honor_labels: false`), and the server's `up` gives a per-producer health series. This rests on A2.11 to A2.13 and A2.16, but no author states uniformity or misattribution as the reason.

**Constraints behind the choice.**
- **Deployment model.** Pull. The server discovers targets, generally on the same network (`practices/pushing.md`).
- **Guarantees.** None on what a producer says about itself; the server's labels win by default.
- **Failure model.** A target that cannot be scraped shows as `up` 0.
- **The exception.** Push via the Pushgateway is recommended only for service-level batch jobs (`practices/pushing.md`).
- **Data model.** Inferred from the pull model (A2.2): the server samples a target's current values at each scrape, so a missed scrape leaves a gap and nothing is queued; a push to the Pushgateway replaces its group, or with `POST` the metrics of the same names in it (A2.22, A2.23).
- **History.** Not examined.

**Costs and dissent.**
- **Push users must opt in to producer-stated identity** (`honor_labels`). The PR #3222 proposal in OpenTelemetry called that a burden when it considered requiring Prometheus users to set `honor_labels`:

  Source: https://docs.google.com/document/d/1BenPf9vsZHCf4JpHWGQBydKZAA4XdH38wuMD7JQnz9A/export?format=txt (quoted as A2.29)

  > However, this is a high friction point for prometheus users, and requires active user intervention.

- **The Pushgateway's non-goals mark statsd as the system that chose otherwise:**

  Source: https://github.com/prometheus/pushgateway/blob/v1.11.4/README.md (quoted as A2.26)

  > The Pushgateway is explicitly not an _aggregator or distributed counter_ but
  > rather a metrics cache. It does not have
  > [statsd](https://github.com/etsy/statsd)-like semantics.

- Pull identity and push identity diverge when OTel data meets Prometheus (A1.39, A1.49).

**Areas this comparable does not speak to.**
- A producer-generated instance id.
- A run or session id.
- A tenant (the Prometheus server).
- A component scope beyond the name prefix.

### A3. Datadog unified service tagging (vendor documentation, read 2026-12-04)

Sources:

- https://docs.datadoghq.com/getting_started/tagging/unified_service_tagging/
- https://docs.datadoghq.com/developers/dogstatsd/datagram_shell/

Both were saved as HTML and checked against their tag-stripped text. They are unversioned vendor pages, live on the date read.

**What it does.**
- **Three reserved tags.** Datadog calls them reserved; the page read gives no MUST.

  Source: https://docs.datadoghq.com/getting_started/tagging/unified_service_tagging/ (quoted as A3.1, A3.2, A3.10, A3.3, A3.4, A3.7, A3.6)

  > Unified service tagging ties Datadog telemetry together by using three reserved tags: env, service, and version. With these three tags, you can: Identify deployment impact with trace and container metrics filtered by version Navigate seamlessly across traces, metrics, and logs with consistent tags View service data based on environment or version in a unified fashion

  > The version tag is expected to change with each new application deployment. Two different versions of your application’s code should have distinct version tags.

  The page's one "required" is conditional, on the environment variables that carry the tags. It sits under "Pod-level metrics", in the "Partial configuration" part of the page's Kubernetes instructions, beside instructions for pod labels (A3.10):

  > The DD_ENV, DD_SERVICE, and DD_VERSION environment variables are only required if you are using APM in your applications; otherwise, you can omit them.

- **The platform supplies them in containers.** Environment variables or orchestrator labels are read by the Datadog Agent:

  > In containerized environments, env, service, and version are set through the service’s environment variables or labels (for example, Kubernetes deployment and pod labels, Docker container labels). The Datadog Agent detects this tagging configuration and applies it to the data it collects from containers.

- **Otherwise, per process** through `DD_ENV`, `DD_SERVICE` and `DD_VERSION`:

  > Since you may run one or more services per host, Datadog recommends scoping these environment variables to a single process.

- **A default when unset (logs):**

  > The official service of a log defaults to the container short-image if no Autodiscovery logs configuration is present.

- **OpenTelemetry's environment variables are accepted:**

  > You can also use the OpenTelemetry Resource Attributes environment variables to set the env, service, and version tags

- **No instance id** is among the three tags. In the pages read, per-container identity comes from Agent enrichment, and DogStatsD v1.2 added a container-id field for that purpose:

  Source: https://docs.datadoghq.com/developers/dogstatsd/datagram_shell/ (quoted as A3.8)

  > The Datadog Agent uses the container ID value to enrich DogStatsD metrics with additional container tags.

  The host tag the Agent adds was not checked (Unverified).

- **Defaults the Agent supplies.** In a Kubernetes cluster that is one environment, `env` can be given once to the Agent, and becomes a host-level tag and the default `env` on APM spans. For APM data in containerized environments, a part of the page outside its per-platform tabs says Datadog sets `version` from the image tag and Git commit when the user has not set it; it requires Agent 7.52.0 or later:

  Source: https://docs.datadoghq.com/getting_started/tagging/unified_service_tagging/ (quoted as A3.11, A3.12, A3.13, A3.14)

  > If your Kubernetes cluster is entirely a single environment, for example, only env:production nodes and workloads, you can provide this to your Agent configuration rather than tagging each workload individually.

  > This establishes this as a host-level tag inherited on all your data associated with each host. This is also applied to all Kubernetes State Metrics and is the default env on your APM spans.

  > For APM data, Datadog sets the version tag for you in the following priority order. If you manually set version, Datadog does not override your version value.

  > If your services run in a containerized environment and image_tag is sufficient for tracking new version deployments, no further configuration is needed.

  The value it sets, in the page's priority table, comes from the image tag, the Git commit or both; the last row reads:

  Source: https://docs.datadoghq.com/getting_started/tagging/unified_service_tagging/ (quoted as A3.16)

  > {image_tag} or {first_7_digits_of_git_commit_sha} if only one is available

  Inferred: A3.10 is an instruction for one set-up, not a rule that APM refuses data without the three variables; in Kubernetes `env`, and in containers `version`, can come from these defaults. Whether APM accepts spans with no `service` was not checked (Unverified).

- **Not every signal on every platform.** On one deployment path the tags reach metrics and traces but not logs:

  Source: https://docs.datadoghq.com/getting_started/tagging/unified_service_tagging/ (quoted as A3.15)

  > On ECS Fargate using Fluent Bit or FireLens, unified service tagging is only available for metrics and traces, not log collection.

**Stated why.**
- Correlation across signals and by deployment (A3.1). On traces:

  Source: https://docs.datadoghq.com/getting_started/tagging/unified_service_tagging/ (quoted as A3.5)

  > Configure the Datadog SDK with DD_ENV to keep the definition of env closer to the application that is generating the traces.

- The stated why is thin. It says what the tags enable, not why these three or why they are reserved.

**Inferred why.**
- Inferred: putting the three tags in environment variables or orchestrator labels lets the platform, through the Agent, stamp them on the signals it collects from a process, so the application need not repeat them (A3.3, A3.4). That is not every signal in every deployment: on ECS Fargate with Fluent Bit or FireLens, logs are left out (A3.15). No author states this as the reason.

**Constraints behind the choice.**
- A Datadog Agent beside the workload, at 6.19 or 7.19 or later, and an SDK version that supports the reserved tags (same page, "Requirements"; not quoted).
- Guarantees, failure model and history: not examined; the page read is a set-up guide.

**Costs and dissent.**
- None found in the pages read.

**Areas this comparable does not speak to.**
- Uniqueness of `service` across a fleet.
- What happens on a duplicate.
- Components inside an application.
- A run id.
- A tenant: the Datadog organisation was not looked at.

### A4. statsd (v0.10.2): a producer that does not identify itself

`statsd/statsd` has no GitHub releases. Its newest tag, `v0.10.2`, was created 2023-08-22 (tag object `c30b159`). `master` was at `f7157b8`, 2025-05-20, and was not used.

**What it does.**
- **A producer sends a name, a value and a type. There is no host, instance, service or version field:**

  Source: https://github.com/statsd/statsd/blob/v0.10.2/README.md, read 2026-12-04 (quoted as A4.1, A4.2)

  > The basic line protocol expects metrics to be sent in the format:
  >
  >     <metricname>:<value>|<type>

  > Each stat is in its own "bucket". They are not predefined anywhere.

- **Values from every producer that uses one name are aggregated into one bucket:**

  Source: https://github.com/statsd/statsd/blob/v0.10.2/docs/metric_types.md (quoted as A4.3)

  > This is a simple counter. Add 1 to the "gorets" bucket.
  > At each flush the current count is sent and reset to 0.

  Inferred from A4.3 and A4.2: two producers sending one counter name are summed, by design.

  Other types share a bucket differently. A gauge keeps the value last assigned to it, and a set counts unique occurrences:

  Source: https://github.com/statsd/statsd/blob/v0.10.2/docs/metric_types.md (quoted as A4.19, A4.20)

  > A gauge will take on the arbitrary value assigned to it, and will maintain its value until it is next set.

  > StatsD supports counting unique occurrences of events between flushes,
  > using a Set to store all occuring events.

  A signed value changes a gauge rather than setting it:

  Source: https://github.com/statsd/statsd/blob/v0.10.2/docs/metric_types.md (quoted as A4.21)

  > Adding a sign to the gauge value will change the value, rather than setting it.

  Inferred from A4.19 and A4.21: two producers that send one gauge name without a sign overwrite each other, so the bucket holds whichever value arrived last; values sent with a sign add to or subtract from the shared value, so several producers contribute to it.

  What the daemon does when two producers send one name with different types was not checked (Unverified).

- **Scaling out keeps aggregation per name, not per producer:**

  Source: https://github.com/statsd/statsd/blob/v0.10.2/docs/cluster_proxy.md (quoted as A4.7)

  > It uses a consistent hashring to send the unique metric names to the same StatsD instances so that
  > the aggregation works properly.

- **The only identity is the daemon's own**, added downstream at flush. This is the statsd daemon's hostname, not the producer's:

  Source: https://github.com/statsd/statsd/blob/v0.10.2/exampleConfig.js (quoted as A4.4, A4.5)

  > globalSuffix:     global suffix to use for sending stats to graphite [default: ""]
  >                       This is particularly useful for sending per host stats by
  >                       settings this value to: require('os').hostname().split('.')[0]

  > prefixStats:      prefix to use for the statsd statistics data for this running instance of statsd [default: statsd]

  Inferred: with one daemon per host, `globalSuffix` stands in for the producers' host. With a central daemon, it names only the daemon.

- **Names stay distinct only by the names producers choose** (a dotted hierarchy). A global prefix is added downstream:

  Source: https://github.com/statsd/statsd/blob/v0.10.2/docs/namespacing.md (quoted as A4.6)

  > Per default all stats are put under `stats` in Graphite, which
  > makes it easier to consolidate them all under one schema.

- **No run id, no tenant, no component scope.**

**Stated why.**
- **The predecessor's author: totals across servers were the point.** This is Cal Henderson, author of Flickr's "Counting & Timing" (2008), which statsd's history page names as its basis (A4.8). It is not the statsd authors' own why.

  Source: https://web.archive.org/web/20081102192254id_/http://code.flickr.com/blog/2008/10/27/counting-timing/ (snapshot of 2008-11-02; the original site no longer serves it) (quoted as A4.9, A4.10)

  > This tends to get quickly further complicated by having multiple machines on which the code runs - every one of Flickr’s web servers will run this code, but we care about how many times they connect to the cache server in total.

  > The UDP packet simply contains the name of the counter to increment.

  Source: https://github.com/statsd/statsd/blob/v0.10.2/docs/history.md (quoted as A4.8)

  > It is based on ideas from
  > Flickr and this post by Cal Henderson: Counting and Timing.

- **Etsy's announcement: zero management overhead.** Ian Malpass, Etsy, "Measure Anything, Measure Everything" (2011). The README names Erik Kastner as statsd's original author, so whether Malpass wrote code is Unverified.

  Source: https://web.archive.org/web/20110222070258id_/http://codeascraft.etsy.com/2011/02/15/measure-anything-measure-everything/ (snapshot of 2011-02-22; codeascraft.com and etsy.com/codeascraft returned HTTP 403) (quoted as A4.11, A4.12, A4.13)

  > Instead of trying to plan out everything we wanted to measure and putting it in a classical configuration management system, we decided to make it ridiculously simple for any engineer to get anything they can count or time into a graph with almost no effort.

  > That means there’s no management overhead for engineers to start tracking something new: simply tell StatsD you want to track “grue.dinners” and it’ll automagically appear in graphite.

  > The application doesn’t care if StatsD is up, down, or on fire; it simply trusts that things will work.

  On producer identity, the post says nothing: **No stated rationale found** for omitting a host or instance. Looked in the post and its comments, as archived, searching case-insensitively for "host", "server", "machine", "identif" and "aggregat". The only hits were "network, machine, and application" (levels of measurement) and a reader's comment about installing on a server.

- **A maintainer: put that level of precision in the key, not in metadata.** mrtazz (MEMBER) on issue #134 (2012). MAINTAINERS.md lists Daniel Schauenberg; that this is the same person is Unverified.

  Source: https://github.com/statsd/statsd/issues/134#issuecomment-7574500 (quoted as A4.14, A4.15)

  > I think if you want that level of precision in your data it would make a lot more sense to actually include that data in the metrics key.

  > I think metadata in the metrics would add more overhead than we would benefit from.

  The request it answered (aantono, NONE):

  Source: https://github.com/statsd/statsd/issues/134 (quoted as A4.18)

  > Add ability to append random monitoring metadata to the end of the pattern, i.e. gorets:1|c|some_monitoring_data=1,more_data=3

  The thread is about metadata on the data counted (the reporter's example is the dates of ticket sales), not about the producer; neither side mentions a host, an instance or a service, and the maintainer left the issue open "for further discussion". Inferred: the same answer would apply to a producer's identity.

- **A later maintainer** (elliotblackburn, MEMBER; MAINTAINERS.md lists Elliot Blackburn), on issue #619 (2019):

  Source: https://github.com/statsd/statsd/issues/619#issuecomment-515373607 (quoted as A4.16)

  > one of the good things about statsd is that the bucket names are very flexible and can be used in a myriad of ways.

**Inferred why.**
- Inferred: a producer that does not identify itself suits a counter meant to be summed across machines (A4.9). A per-producer identity would split the sum the system exists to make. It also fits fire-and-forget UDP (A4.13), where the receiver cannot ask the sender anything.

**Constraints behind the choice.**
- **Deployment model.** UDP fire-and-forget to a local or central daemon.
- **Store.** Graphite, with a dotted hierarchy of names.
- **Guarantees.** None on delivery.
- **Failure model.** A lost packet only skews a graph (A4.13).

**Costs and dissent.**
- **Vendors extended the format with tags, incompatibly** (user report, mcandre, NONE):

  Source: https://github.com/statsd/statsd/issues/619 (quoted as A4.17)

  > InfluxDB and Datadog both extended the statsd format to include tags, but each did so with their own special separator syntax (comma `,` vs. colon `:`).

  DogStatsD's tags are optional (A3.9), and DogStatsD later added a container-id field so its Agent can attach the producer's identity (A3.8):

  Source: https://docs.datadoghq.com/developers/dogstatsd/datagram_shell/ (quoted as A3.9)

  > <TAG_KEY_1>:<TAG_VALUE_1>,<TAG_2> No A comma separated list of strings.

- **Prometheus's Pushgateway names statsd as the system it chose not to be** (A2.26).

**Areas this comparable does not speak to.**
- Uniqueness.
- Duplicate claims.
- Components.
- Run ids.
- Tenants.

## B. Logs and events

### B1. Syslog, RFC 5424 (March 2009, Standards Track) and RFC 3164 (August 2001, Informational)

Sources: `https://www.rfc-editor.org/rfc/rfc5424.txt` (R. Gerhards, Adiscon GmbH, "Category: Standards Track", "Obsoletes: 3164") and `https://www.rfc-editor.org/rfc/rfc3164.txt` (C. Lonvick, Cisco Systems, "Category: Informational"). Read 2026-12-04. Local: `rfc5424.txt`, `rfc3164.txt`.

**What it does.**
**What a producer states.** The RFC 5424 HEADER carries HOSTNAME, APP-NAME, PROCID and MSGID. Every one of them may be the NILVALUE `-` by the ABNF, so none is mandatory in content:

Source: https://www.rfc-editor.org/rfc/rfc5424.txt (quoted as B1.24, B1.25)

> HOSTNAME = NILVALUE / 1*255PRINTUSASCII

> APP-NAME = NILVALUE / 1*48PRINTUSASCII PROCID = NILVALUE / 1*128PRINTUSASCII MSGID = NILVALUE / 1*32PRINTUSASCII

- HOSTNAME is the machine, with a SHOULD and an order of preference:

  Source: https://www.rfc-editor.org/rfc/rfc5424.txt (quoted as B1.1, B1.2, B1.3)

  > The HOSTNAME field identifies the machine that originally sent the syslog message.

  > A syslog application SHOULD provide the most specific available value first. The order of preference for the contents of the HOSTNAME field is as follows: 1. FQDN 2. Static IP address 3. hostname 4. Dynamic IP address 5. the NILVALUE

  > Syslog applications SHOULD consistently use the same value in the HOSTNAME field for as long as possible. The NILVALUE SHOULD only be used when the syslog application has no way to obtain its real hostname. This situation is considered highly unlikely.

- APP-NAME is the application, SHOULD, may be NILVALUE, may be operator-assigned:

  Source: https://www.rfc-editor.org/rfc/rfc5424.txt (quoted as B1.4, B1.5, B1.6; the sentence appears under both APP-NAME and MSGID)

  > The APP-NAME field SHOULD identify the device or application that originated the message. It is a string without further semantics. It is intended for filtering messages on a relay or collector.

  > The NILVALUE MAY be used when the syslog application has no idea of its APP-NAME or cannot provide that information. It may be that a device is unable to provide that information either because of a local policy decision, or because the information is not available, or not applicable, on the device.

  > This field MAY be operator-assigned.

- PROCID is not normatively an identity at all; its one interoperable meaning is discontinuity:

  Source: https://www.rfc-editor.org/rfc/rfc5424.txt (quoted as B1.7, B1.8)

  > PROCID is a value that is included in the message, having no interoperable meaning, except that a change in the value indicates there has been a discontinuity in syslog reporting. The field does not have any specific syntax or semantics; the value is implementation-dependent and/or operator-assigned. The NILVALUE MAY be used when no value is provided.

  > The PROCID field is often used to provide the process name or process ID associated with a syslog system. The NILVALUE might be used when a process ID is not available. On an embedded system without any operating system process ID, PROCID might be a reboot ID.

- MSGID is the type of message, SHOULD:

  Source: https://www.rfc-editor.org/rfc/rfc5424.txt (quoted as B1.11)

  > The MSGID SHOULD identify the type of message. For example, a firewall might use the MSGID "TCPIN" for incoming TCP traffic and the MSGID "TCPOUT" for outgoing TCP traffic. Messages with the same MSGID should reflect events of the same semantics. The MSGID itself is a string without further semantics. It is intended for filtering messages on a relay or collector.

- The `origin` SD-ID can carry software name and version, all OPTIONAL:

  Source: https://www.rfc-editor.org/rfc/rfc5424.txt (quoted as B1.17, B1.19, B1.20)

  > The SD-ID "origin" MAY be used to indicate the origin of a syslog message. The following parameters can be used. All parameters are OPTIONAL. Specifying any of these parameters is primarily an aid to log analyzers and similar applications.

  > The "software" parameter uniquely identifies the software that generated the message. If it is used, "enterpriseId" SHOULD also be specified, so that a specific vendor's software can be identified. The "software" parameter is not the same as the APP-NAME header field. It MUST always contain the name of the generating software, whereas APP-NAME can contain anything else, including an operator- configured value.

  > The "swVersion" parameter uniquely identifies the version of the software that generated the message. If it is used, the "software" and "enterpriseId" parameters SHOULD be provided, too.

  So RFC 5424 separates an operator-assignable application label (APP-NAME) from a vendor-scoped software identity (`origin software` + `enterpriseId`), and only the second "uniquely identifies" anything, and only if present.

- RFC 3164 (the earlier, Informational description of practice) had a TAG instead of APP-NAME/PROCID:

  Source: https://www.rfc-editor.org/rfc/rfc3164.txt (quoted as B1.26)

  > The value in the TAG field will be the name of the program or process that generated the message.

**Uniqueness and coordination.** Nothing in the HEADER is unique by construction. HOSTNAME's uniqueness rests on DNS (FQDN first, B1.2), with other values allowed when an FQDN is not available (B1.34); APP-NAME is "a string without further semantics" (B1.4). Where the RFC does speak of uniqueness, it is of names and software, not of senders: SD-IDs "uniquely identify the type and purpose of the SD-ELEMENT" (B1.12), the `origin` parameter `software` "uniquely identifies the software that generated the message" (B1.19) and `swVersion` "uniquely identifies the version of the software that generated the message" (B1.20), and the enterprise number behind them comes from a registry:

Source: https://www.rfc-editor.org/rfc/rfc5424.txt (quoted as B1.35)

> The number that follows MUST be unique and MUST be registered with IANA as per RFC 2578 [RFC2578].

No field identifies one running sender uniquely. Restart: a change of PROCID signals a discontinuity, but the RFC itself warns it cannot be relied on to detect a restart:

Source: https://www.rfc-editor.org/rfc/rfc5424.txt (quoted as B1.9)

> PROCID can enable log analyzers to detect discontinuities in syslog reporting by detecting a change in the syslog process ID. However, PROCID is not a reliable identification of a restarted process since the restarted syslog process might be assigned the same process ID as the previous syslog process.

Duplicate claims: the RFC defines no behaviour when two originators use the same HOSTNAME/APP-NAME. RFC 3164 says a relay does not check HOSTNAME:

Source: https://www.rfc-editor.org/rfc/rfc3164.txt (quoted as B1.28)

> Additionally, the relay does not need to validate that the value in the HOSTNAME field matches the hostname or IP address of the device sending the message.

**A component inside an application.** No dedicated field. PROCID may carry a group such as a transaction id (B1.10), and MSGID the type of message (B1.11). Neither is a component identity.

**Names that stay distinct downstream.** For structured-data names (the closest thing syslog has to a table or schema name), RFC 5424 has a two-registry scheme: names without `@` are IETF/IANA-registered; anyone else qualifies a name with their Private Enterprise Number.

Source: https://www.rfc-editor.org/rfc/rfc5424.txt (quoted as B1.12, B1.13, B1.14)

> SD-IDs are case-sensitive and uniquely identify the type and purpose of the SD-ELEMENT. The same SD-ID MUST NOT exist more than once in a message.

> Names that do not contain an at-sign ("@", ABNF %d64) are reserved to be assigned by IETF Review as described in BCP26 [RFC5226]. Currently, these are the names defined in Section 7. Names of this format are only valid if they are first registered with the IANA.

> Anyone can define additional SD-IDs using names in the format name@<private enterprise number>, e.g., "ourSDID@32473".

Parameter names are scoped by their SD-ID:

Source: https://www.rfc-editor.org/rfc/rfc5424.txt (quoted as B1.15)

> PARAM-NAME is case-sensitive. IANA controls all PARAM-NAMEs, with the exception of those in SD-IDs whose names contain an at-sign. The PARAM-NAME scope is within a specific SD-ID. Thus, equally named PARAM-NAME values contained in two different SD-IDs are not the same.

Two definitions of one name: forbidden by a change-control rule rather than detected; a change needs a new name:

Source: https://www.rfc-editor.org/rfc/rfc5424.txt (quoted as B1.16)

> Once SD-IDs and PARAM-NAMEs are defined, syntax and semantics of these objects MUST NOT be altered. Should a change to an existing object be desired, a new SD-ID or PARAM-NAME MUST be created and the old one remain unchanged. OPTIONAL PARAM-NAMEs MAY be added to an existing SD-ID.

The RFC defines no detection or resolution when two parties under one PEN (or one party carelessly) define one SD-ID differently.

**Where identity is stated and who supplies it.** In every message, by the originator; APP-NAME and MSGID "MAY be operator-assigned" (B1.6), PROCID is "implementation-dependent and/or operator-assigned" (B1.7). HOSTNAME comes from the host. Relays: RFC 5424 forbids transport alteration and specifies no relay behaviour:

Source: https://www.rfc-editor.org/rfc/rfc5424.txt (quoted as B1.21, B1.22, B1.23)

> Any syslog transport protocol MUST NOT deliberately alter the syslog message.

> A collector MAY ignore malformed STRUCTURED-DATA elements. A relay MUST forward malformed STRUCTURED-DATA without any alteration.

> RFC 3164 describes relay behavior. This document does not specify relay behavior. This might be done in a separate document.

RFC 3164, which does describe relays, says a relay forwards a well-formed packet unchanged (B1.27) and, for a packet lacking a valid TIMESTAMP, adds a TIMESTAMP and SHOULD add a HOSTNAME, but cannot add the TAG:

Source: https://www.rfc-editor.org/rfc/rfc3164.txt (quoted as B1.27, B1.29, B1.30)

> If the relay finds that it is configured to forward the received packet, then it MUST do so without making any changes to the packet.

> It SHOULD additionally add a HOSTNAME and a space character after the TIMESTAMP.

> Since the relay would have no way to determine the originating process from the device that originated the message, the TAG value cannot be determined and will not be included.

**Tying a run to a producer.** Only via PROCID, and only as a discontinuity signal (B1.7, B1.9). A PROCID alone does not say which host or app it belongs to; it is read beside HOSTNAME and APP-NAME in the same header.

**Identity and a tenant-like key.** No tenant concept. The PEN in an SD-ID names the organisation that defines the name, not a tenant of the data.

**Stated why.**
- APP-NAME and MSGID: "It is intended for filtering messages on a relay or collector." (B1.4, B1.11), RFC text, author R. Gerhards (RFC authorship). HOSTNAME: no purpose sentence; the RFC explains only its fallback order, "In practice, not all syslog applications are able to provide an FQDN. As such, other values MAY also be present in HOSTNAME." (B1.34)
- NILVALUE for APP-NAME: a device may lack the value "because of a local policy decision, or because the information is not available, or not applicable, on the device" (B1.5).
- PROCID: discontinuity detection, and its own limit (B1.7, B1.9).
- `origin`: "primarily an aid to log analyzers and similar applications" (B1.17); PEN: "By specifying a private enterprise number, the vendor allows more specific processing of the message." (B1.18)
- The whole format: a common foundation, so other standards do not each invent their own:

  Source: https://www.rfc-editor.org/rfc/rfc5424.txt (quoted as B1.32)

  > Without this document, each other standard needs to define its own syslog packet format and transport mechanism, which over time will introduce subtle compatibility issues.

- Transport non-alteration: "Otherwise, end-to-end cryptographic verifiers (such as signatures) will be broken." (B1.33; RFC 5424 text a few sentences after B1.21)
- `name@PEN` for SD-IDs: **No stated rationale found** beyond B1.18. Read §6.3.2, §6.3.3, §6.3.4 and §7.2 in full, and searched the whole of RFC 5424 for "enterprise number", "private enterprise", "collision" and "conflict"; §9 (IANA Considerations) and the appendix were not read in full.

**Inferred why.**
- Inferred: `name@PEN` reuses an existing global registry (IANA PENs) so that anyone can mint non-colliding SD-ID names with no coordination beyond a one-time PEN registration.
- Inferred: HOSTNAME, PROCID and MSGID may also be NILVALUE for the reason the RFC states for APP-NAME (B1.5): the RFC codifies a protocol already deployed on devices that cannot always know these values (B1.31).

**Constraints behind the choice.**
- No delivery guarantee: "Because there is no mechanism described within this document to ensure delivery, and the underlying transport may be unreliable (e.g., UDP), some messages may be lost." (B1.36)
- Existing practice: the RFC obsoletes an Informational document "describing some implementations found in the field" (B1.31).
- Inferred: with no acknowledgement and no registry of senders, identity is a self-stated label for filtering (B1.4), not an authenticated or coordinated identity.
- Deployment model beyond the relays RFC 3164 describes (B1.23): not examined.

**Costs and dissent.**
- The RFC itself records PROCID's weakness as a restart detector (B1.9).
- RFC 3164 relays rewrite headers of malformed packets and lose the TAG (B1.30); RFC 5424 left relay behaviour unspecified (B1.23).
- No issue threads exist for an RFC; IETF mailing-list archives were not examined (see "Candidates not examined, or dropped").

**Areas this comparable does not speak to.**
- A version per declaration of a schema (an SD-ID never changes, B1.16; there is no version field for it).
- A tenant-like key.
- A generated per-run id (PROCID is whatever the implementation puts there).

### B2. Elastic Common Schema v9.5.0 and Beats v9.5.7

Sources at pin `elastic/ecs@v9.5.0`: `schemas/service.yml`, `agent.yml`, `host.yml`, `data_stream.yml`, `event.yml`, `ecs.yml`; `docs/reference/ecs-guidelines.md`, `ecs-custom-fields-in-ecs.md`, `ecs-faq.md`; `rfcs/text/0009-data_stream-fields.md`, `rfcs/text/0002-rfc-environment.md`. `elastic/beats@v9.5.7`: `libbeat/cmd/instance/beat.go`, `pkg/systemmetrics/report/metrics_common.go`, `libbeat/publisher/processing/default.go`. Unpinned: Elastic blog post (2020-12-23, by Nicolas Ruflin) and the Fleet "data streams" docs page. PR `elastic/ecs#1367` via GitHub API. Read 2026-12-04. ECS's `.github/CODEOWNERS` at the pin reads `* @elastic/ecs` (B2.50), so schema and docs text is owned by the ECS team.

**What it does.**
**What a producer states.** ECS mandates only `@timestamp` and `ecs.version`; every identity field is optional. "Core" and "extended" are levels, not requirements.

Source: https://raw.githubusercontent.com/elastic/ecs/v9.5.0/schemas/ecs.yml (quoted as B2.14)

> ECS version this event conforms to. `ecs.version` is a required field and must exist in all events.

Source: https://raw.githubusercontent.com/elastic/ecs/v9.5.0/docs/reference/ecs-guidelines.md (quoted as B2.15, B2.16)

> * The document MUST have the `@timestamp` field.

> Extended fields may apply to more narrow use cases, or may be more open to interpretation depending on the use case. Extended fields are more likely to change over time.

The `service.*` set (core: `name`, `id`, `type`, `version`, `state`; extended: `environment`, `node.name`, `node.roles`, `ephemeral_id`, `address`):

Source: https://raw.githubusercontent.com/elastic/ecs/v9.5.0/schemas/service.yml (quoted as B2.1, B2.7, B2.6)

> Name of the service data is collected from. The name of the service is normally user given. This allows for distributed services that run on multiple hosts to correlate the related instances based on the name.

> Version of the service the data was collected from. This allows to look at a data set only for a specific version of a service.

> Identifies the environment where the service is running. If the same service runs in different environments (production, staging, QA, development, etc.), the environment can identify other instances of the same service. Can also group services and applications from the same environment.

`service.environment` is marked beta in the schema. The one default the schema states for an identity field:

Source: https://raw.githubusercontent.com/elastic/ecs/v9.5.0/schemas/service.yml (quoted as B2.49)

> For Beats the `service.name` is by default a copy of the `service.type` field if no name is specified.

The `agent.*` set describes the collecting software (e.g. Filebeat, or an APM agent in the app), not the observed service:

Source: https://raw.githubusercontent.com/elastic/ecs/v9.5.0/schemas/agent.yml (quoted as B2.9, B2.11)

> Unique identifier of this agent (if one exists). Example: For Beats this would be beat.id.

> This is a name that can be given to an agent. This can be helpful if for example two Filebeat instances are running on the same host but a human readable separation is needed on which Filebeat instance data is coming from.

**Uniqueness and coordination.** ECS uses SHOULD-level guidance and leaves uniqueness to the operator or the shipper. It names three levels: the service, one node of it, and one run:

Source: https://raw.githubusercontent.com/elastic/ecs/v9.5.0/schemas/service.yml (quoted as B2.2, B2.3, B2.4, B2.5)

> Unique identifier of the running service. If the service is comprised of many nodes, the `service.id` should be the same for all nodes. This id should uniquely identify the service. This makes it possible to correlate logs and metrics for one specific service, no matter which particular node emitted the event. Note that if you need to see the events from one specific host of the service, you should filter on that `host.name` or `host.id` instead.

> Name of a service node. This allows for two nodes of the same service running on the same host to be differentiated. Therefore, `service.node.name` should typically be unique across nodes of a given service.

> In cases where the service doesn't have the concept of a node name, the host name or container name can be used to distinguish running instances that make up this service. If those do not provide uniqueness (e.g. multiple instances of the service running on the same host) - the node name can be manually set.

> Ephemeral identifier of this service (if one exists). This id normally changes across restarts, but `service.id` does not.

Source: https://raw.githubusercontent.com/elastic/ecs/v9.5.0/schemas/agent.yml (quoted as B2.10)

> Ephemeral identifier of this agent (if one exists). This id normally changes across restarts, but `agent.id` does not.

Source: https://raw.githubusercontent.com/elastic/ecs/v9.5.0/schemas/host.yml (quoted as B2.13)

> Unique host id. As hostname is not always unique, use values that are meaningful in your environment.

Beats implements the agent pair with no coordination: a random UUIDv4 generated at start and replaced by the one in `meta.json` in the data directory if a valid one is there, otherwise written there (`agent.id`); and a fresh UUIDv4 at every process start (`agent.ephemeral_id`). Both are added to each event by the default Beat publisher pipeline:

Source: https://raw.githubusercontent.com/elastic/beats/v9.5.7/libbeat/cmd/instance/beat.go (quoted as B2.47, B2.40, B2.39)

> id, err := uuid.NewV4()

> metaPath := b.Info.Paths.Resolve(paths.Data, "meta.json")

> // file does not exist or ID is invalid or first start time is not defined, let's create a new one

Start-up stops with an error when the persisted id cannot be made, loaded or written. `NewBeat` returns the error of generating it; `configure` returns what `LoadMeta` returns; and `LoadMeta` returns an error when `meta.json` cannot be opened or decoded, or a new one cannot be created, synced, closed, encoded or moved into place. The ephemeral id's generation discards its error (B2.41).

Source: https://raw.githubusercontent.com/elastic/beats/v9.5.7/libbeat/cmd/instance/beat.go (read 2026-12-04) (quoted as B2.51, B2.52)

> err = b.LoadMeta(metaPath)

> return fmt.Errorf("failed to create temporary Beat meta file: %w", err)

Source: https://raw.githubusercontent.com/elastic/beats/v9.5.7/pkg/systemmetrics/report/metrics_common.go (quoted as B2.41)

> func init() { startTime = time.Now() ephemeralID, _ = uuid.NewV4() }

Source: https://raw.githubusercontent.com/elastic/beats/v9.5.7/libbeat/publisher/processing/default.go (quoted as B2.42; `WithAgentMeta` in `default.go`, B2.48)

> "ephemeral_id": info.EphemeralID.String(), "id": info.ID.String(), "name": hostname, "type": info.Beat, "version": info.Version,

> MakeDefaultBeatSupport automatically adds the `ecs.version`, `host.name` and `agent.X` fields // to each event.

That every Beat uses `MakeDefaultBeatSupport` was not checked (Unverified).

What happens on a duplicate claim: nothing in ECS or the Beats code read detects two producers claiming one `service.id`, `service.name` or `agent.id` (Inferred from absence in the files read; e.g. a copied `meta.json` would duplicate `agent.id`, which no read code checks).

**A component inside an application.** `service.node.roles` distinguishes roles of one service (B2.8). `event.module` and `event.dataset` name the module and the kind of log within a source:

Source: https://raw.githubusercontent.com/elastic/ecs/v9.5.0/schemas/event.yml (quoted as B2.21, B2.20)

> If your monitoring agent supports the concept of modules or plugins to process events of a given source (e.g. Apache logs), `event.module` should contain the name of this module.

> If an event source publishes more than one type of log or events (e.g. access log, error log), the dataset is used to specify which one the event comes from. It's recommended but not required to start the dataset name with the module name, followed by a dot, then the dataset name.

All are per-event fields; ECS has no separate declaration.

**Names that stay distinct downstream.** Two mechanisms.

1. Where data is stored: the data stream name is built from three fields, and the dataset (not the producer) is the schema-bearing part:

   Source: https://raw.githubusercontent.com/elastic/ecs/v9.5.0/schemas/data_stream.yml (quoted as B2.17, B2.18, B2.19)

   > In the new data stream naming scheme the value of the data stream fields combine to the name of the actual data stream in the following manner: `{data_stream.type}-{data_stream.dataset}-{data_stream.namespace}`.

   > The field can contain anything that makes sense to signify the source of the data. Examples include `nginx.access`, `prometheus`, `endpoint` etc. For data streams that otherwise fit, but that do not have dataset set we use the value "generic" for the dataset value.

   > A user defined namespace. Namespaces are useful to allow grouping of data. Many users already organize their indices this way, and the data stream naming scheme now provides this best practice as a default. Many users will populate this field with `default`. If no value is used, it falls back to `default`.

   Defaults: `dataset=generic`, `namespace=default`. Dataset names are not registered; the dotted `module.dataset` prefix is "recommended but not required" (B2.20).

2. Custom fields inside a document: ECS does not govern them and suggests avoiding collision with future ECS fields by nesting under a proper name or by capitalisation:

   Source: https://raw.githubusercontent.com/elastic/ecs/v9.5.0/docs/reference/ecs-custom-fields-in-ecs.md (quoted as B2.32, B2.34, B2.35)

   > However, ECS does not define anything about custom fields. By definition, they are additional fields, exactly as the user or the integration defines them, independently of ECS.

   > ECS tries to model information by using the name of concepts, and avoids proper names such as tool names, project names or company names. By extension, nesting custom fields under a proper name is a relatively safe approach to adding custom fields. This is the approach taken by Filebeats modules, for example.

   > Since ECS doesn’t use capitalization for field names, this approach virtually guarantees that custom fields will not conflict with future ECS fields.

   Conflicts are resolved by renaming at ingest:

   Source: https://raw.githubusercontent.com/elastic/ecs/v9.5.0/docs/reference/ecs-faq.md (quoted as B2.36)

   > The [rename processor](elasticsearch://reference/enrich-processor/rename-processor.md) can help you resolve field conflicts.

   What happens when two producers define one field differently in one data stream is not stated in the ECS files read (Unverified here: Elasticsearch mapping behaviour was not examined).

**Where identity is stated and who supplies it.** On every event. `service.name` "is normally user given" (B2.1). `agent.*` is stamped by the shipper itself (B2.42). The ECS RFC for `service.environment` places it in agent configuration, and per monitor where one agent observes several services:

Source: https://raw.githubusercontent.com/elastic/ecs/v9.5.0/rfcs/text/0002-rfc-environment.md (quoted as B2.37, B2.38)

> `service.environment` will typically be used as a "static attribute" primarily defined in the APM agent and synthetics agent (ie Heartbeat) configuration.

> An important difference with APM agents is that an Heartbeat agent is likely to simultenaously run synthetics tests on multiple services spread across multiple environments. The qualification of the `service.name`and `service.environment` are defined per `heartbeat.monitor` rather than globally.

Agent identity survives transport:

Source: https://raw.githubusercontent.com/elastic/ecs/v9.5.0/schemas/agent.yml (quoted as B2.12)

> The agent information does not change if data is sent through queuing systems like Kafka, Redis, or processing systems such as Logstash or APM Server.

Fleet (live docs) propagates the namespace from the agent policy, i.e. platform configuration, not the application:

Source: https://www.elastic.co/docs/reference/fleet/data-streams (quoted as B2.31)

> You can also use matching patterns to give users access to data when creating user roles. By default the namespace defined for an Elastic Agent policy is propagated to all integrations in that policy.

**Tying a run to a producer.** `agent.ephemeral_id` / `service.ephemeral_id` sit beside the stable `agent.id` / `service.id` on the same event (B2.5, B2.10, B2.42). The ephemeral id alone is a random UUID (B2.41); a consumer learns the producer only from the other fields on the event (Inferred from the code).

**Identity and a tenant-like key.** Kept apart. `data_stream.namespace` is the grouping and access-control key, and is not the service identity. ECS's own RFC example puts an application name in it (`billing-app`, B2.23), while Fleet's docs describe environment, team or business unit:

Source: https://www.elastic.co/docs/reference/fleet/data-streams (quoted as B2.30)

> namespace A user-configurable arbitrary grouping, such as an environment (dev, prod, or qa), a team, or a strategic business unit.

ECS also has a separate `organization.id`/`organization.name` field set ("These fields help you arrange or filter data stored in an index by one or multiple organizations." B2.46, `schemas/organization.yml`). No source read calls `namespace` a tenant. The lead "namespace as tenant" is **not found** in those words; the nearest is B2.30 and the access-control use in B2.27 and B2.31.

**Stated why.**
- `service.name`: correlation of instances across hosts by name (B2.1). `service.id`: correlation across nodes (B2.2). `service.node.name`: telling apart two nodes on one host (B2.3). `service.version`: filtering by version (B2.7). Speaker: ECS schema text (`@elastic/ecs` CODEOWNERS).
- Agent name: human-readable separation of two shippers on one host (B2.11).
- Data stream fields (RFC 0009, authors `@roncohen` and `@ruflin`, B2.25):

  Source: https://raw.githubusercontent.com/elastic/ecs/v9.5.0/rfcs/text/0009-data_stream-fields.md (quoted as B2.22, B2.23)

  > When introducing the new indexing strategy for Elastic Agent which uses data streams, we found that adding a few [constant_keyword](https://www.elastic.co/guide/en/elasticsearch/reference/master/keyword.html#constant-keyword-field-type) fields corresponding to the central components in the new indexing strategy would be advantageous.

  > For example, it's often the case that you'd want to find only documents that contain logs from a certain service or logs from a given namespace. For a query such as `data_stream.type: logs AND data_stream.namespace: billing-app` Elasticsearch can quickly determine that only a small subset of the indices are relevant to search through.

- Naming scheme (Elastic blog, Nicolas Ruflin, Elastic; that GitHub `ruflin` is the same person is Unverified):

  Source: https://www.elastic.co/blog/an-introduction-to-the-elastic-data-stream-naming-scheme (quoted as B2.26, B2.28, B2.27, B2.29)

  > type: Generic type describing the data dataset: Describes the data ingested and its structure namespace: User-configurable arbitrary grouping

  > Reduced number of fields per index: As the data is split up per data set across multiple data streams, each data stream contains a minimal set of fields. This leads to better space efficiency and faster queries.

  > More granular control of the data: Having the data split up by data set and namespace allows granular control over rollover, retention, and security permissions. Flexibility: Users can use the namespace to divide and organize data in any way they want.

  > Fewer ingest permissions needed: Before, the setup of templates and ingest pipelines was performed by the Elastic Agent. As this now happens in a centralized way, the ingestion tool only needs permissions to append data.

- Custom-field guidance: avoiding conflict with future ECS fields (B2.33, B2.35).
- `agent.id` persisted vs `ephemeral_id` per start: **No stated rationale found** beyond the schema's "normally changes across restarts" (B2.10). Looked in `agent.yml`, the Beats code above (comments only), and did not search Beats PR history.

**Inferred why.**
- Inferred: the id pair lets a consumer both group by a long-lived shipper and detect a restart, without any coordination (both are random UUIDs).
- Inferred: the dataset, not the producer, is the storage key because the stated benefit is fewer fields per index (B2.28): one schema per stream, whoever ships it.

**Constraints behind the choice.**
- `constant_keyword` fields used to prune indices at query time (B2.22, B2.23).
- Central setup of templates so that shippers need only append rights (B2.29).
- ECS does not govern fields it did not define (B2.32). That does not explain why its own identity fields are optional while `@timestamp` and `ecs.version` are required (B2.14, B2.15). **No stated rationale found** in the passages quoted in B2; the ECS repository's issues and pull requests were not searched for one.
- Inferred: one shared Elasticsearch store receives many shippers, which is why a dataset name, not a producer, decides the stream (B2.17, B2.28).
- Guarantees, failure model and history: not examined. What Elasticsearch does when two producers map one field differently is listed under "Candidates not examined, or dropped".

**Costs and dissent.**
- RFC 0009 records an unresolved conflict with `event.*` fields:

  Source: https://raw.githubusercontent.com/elastic/ecs/v9.5.0/rfcs/text/0009-data_stream-fields.md (quoted as B2.24)

  > Concerns have been raised about how these fields relate to the event fields. Specifically, `event.type`, `event.kind`, `event.category` etc. Specifically, `data_stream.type` seems closer to `event.kind` than `event.type`. There are other inconsistencies here and we didn't find a way to square this concern at the time.

- The data_stream RFC was rolled back from stage 3 to stage 2 and the fields remain beta:

  Source: https://github.com/elastic/ecs/pull/1367 (quoted as B2.43; PR #1367 by `ebeahan`, MEMBER)

  > Rolling back `data_stream` fields RFC to stage 2 (candidate) based on the decision to introduce fields as `beta` for now

- A discrepancy, not resolved here: the RFC lists only a length limit for `namespace` (B2.44) and its examples use hyphens (`billing-app`, `web-frontend`), while the current schema says "Must not contain `-`" (B2.45).
- `service.node.role` is deprecated in favour of `node.roles` (schema text).

**Areas this comparable does not speak to.**
- What happens when two producers claim one `service.id` or `agent.id`.
- A definition version or hash for a dataset (ECS versions the schema, `ecs.version`, not each dataset).

### B3. CloudEvents ce@v1.0.2

Sources at pin `cloudevents/spec@ce@v1.0.2`: `cloudevents/spec.md`, `cloudevents/primer.md`, `OWNERS`, `community/GOVERNANCE.md`. GitHub API: issue #331 and PR #391 (with comments; #403 and #422 fetched, not quoted). Read 2026-12-04. Roles: `duglin` is listed under `admins:` in `OWNERS` at the pin (B3.28) and is COLLABORATOR as fetched; `alanconway` (PR #391 author) and `cneijenhuis` are CONTRIBUTOR as fetched; `n3wscott` MEMBER.

**What it does.**
**What a producer states.** Four REQUIRED attributes: `id`, `source`, `specversion`, `type`. `subject`, `time`, `dataschema`, `datacontenttype` are OPTIONAL. No version of the producer, no instance, no environment.

Source: https://raw.githubusercontent.com/cloudevents/spec/ce@v1.0.2/cloudevents/spec.md (quoted as B3.1, B3.2; constraints of `id`, B3.3, B3.5; constraints of `source`)

> Identifies the event. Producers MUST ensure that `source` + `id` is unique for each distinct event. If a duplicate event is re-sent (e.g. due to a network error) it MAY have the same `id`. Consumers MAY assume that Events with identical `source` and `id` are duplicates.

> - REQUIRED - MUST be a non-empty string - MUST be unique within the scope of the producer

> Identifies the context in which an event happened. Often this will include information such as the type of the event source, the organization publishing the event or the process that produced the event. The exact syntax and semantics behind the data encoded in the URI is defined by the event producer.

> - REQUIRED - MUST be a non-empty URI-reference - An absolute URI is RECOMMENDED

Terms:

Source: https://raw.githubusercontent.com/cloudevents/spec/ce@v1.0.2/cloudevents/spec.md (quoted as B3.6, B3.7)

> The "producer" is a specific instance, process or device that creates the data structure describing the CloudEvent.

> The "source" is the context in which the occurrence happened. In a distributed system it might consist of multiple [Producers](#producer). If a source is not aware of CloudEvents, an external producer creates the CloudEvent on behalf of the source.

**Uniqueness and coordination.** `source` + `id` uniqueness is a MUST on producers. A unique `source` per producer is only a MAY; producers sharing a source MUST collaborate. The spec states how, but not who guarantees it:

Source: https://raw.githubusercontent.com/cloudevents/spec/ce@v1.0.2/cloudevents/spec.md (quoted as B3.4)

> An application MAY assign a unique `source` to each distinct producer, which makes it easy to produce unique IDs since no other producer will have the same source. The application MAY use UUIDs, URNs, DNS authorities or an application-specific scheme to create unique `source` identifiers. A source MAY include more than one producer. In that case the producers MUST collaborate to ensure that `source` + `id` is unique for each distinct event.

Source: https://raw.githubusercontent.com/cloudevents/spec/ce@v1.0.2/cloudevents/primer.md (quoted as B3.13)

> We are implicitly making a claim here that no two events will share the same `id` value, but do not provide an explanation as to how this is guaranteed, since this is out of the scope of this spec. The only exception to this is if some replay of the event is supported, and in those cases, the `id` can then be used to detect this.

On a duplicate: consumers MAY treat equal `source` + `id` as the same event (B3.1). So two producers that wrongly share a `source` and collide on `id` would have distinct events deduplicated (Inferred from B3.1). Restart ids: not addressed.

**A component inside an application.** `source` may name a sub-context; `subject` qualifies within a source:

Source: https://raw.githubusercontent.com/cloudevents/spec/ce@v1.0.2/cloudevents/spec.md (quoted as B3.10)

> In publish-subscribe scenarios, a subscriber will typically subscribe to events emitted by a `source`, but the `source` identifier alone might not be sufficient as a qualifier for any specific event if the `source` context has internal sub-structure.

**Names that stay distinct downstream.** Event type names SHOULD carry a reverse-DNS prefix naming the defining organisation:

Source: https://raw.githubusercontent.com/cloudevents/spec/ce@v1.0.2/cloudevents/spec.md (quoted as B3.8)

> - SHOULD be prefixed with a reverse-DNS name. The prefixed domain dictates the organization which defines the semantics of this event type.

Schema identity is a separate OPTIONAL URI, with a SHOULD on change:

Source: https://raw.githubusercontent.com/cloudevents/spec/ce@v1.0.2/cloudevents/spec.md (quoted as B3.9)

> Identifies the schema that `data` adheres to. Incompatible changes to the schema SHOULD be reflected by a different URI.

Source: https://raw.githubusercontent.com/cloudevents/spec/ce@v1.0.2/cloudevents/primer.md (quoted as B3.18)

> When a CloudEvent's data changes in a backwardly-incompatible way, the value of the `type` attribute should generally change. The event producer is encouraged to produce both the old event and the new event for some time (potentially forever) in order to avoid disrupting consumers.

Extension attribute names: a flat space; collision avoided by descriptive naming and a shared list, not by a prefix:

Source: https://raw.githubusercontent.com/cloudevents/spec/ce@v1.0.2/cloudevents/spec.md (quoted as B3.11)

> New extension definitions SHOULD use a name that is descriptive enough to reduce the chances of name collisions with other extensions. In particular, extension authors SHOULD check the [documented extensions](documented-extensions.md) document for the set of known extensions - not just for possible name conflicts but for extensions that might be of interest.

Two producers defining one type differently: no mechanism (Inferred: the reverse-DNS SHOULD makes it the domain owner's problem).

**Where identity is stated and who supplies it.** On every event, by the producer. When an intermediary acts on the source's behalf, the attributes describe the source, not the intermediary; when it processes the event's meaning, typically changing its `data`, it may need to be treated as a new source, and its `source` and `id` are then expected to change:

Source: https://raw.githubusercontent.com/cloudevents/spec/ce@v1.0.2/cloudevents/primer.md (quoted as B3.16, B3.17)

> However, when the entity that is constructing/populating the CloudEvents attributes is acting on behalf of the event source, the values of those attributes are meant to describe the event or the event source and not the entity calculating the CloudEvent attribute values.

> However, if this entity is performing some type of semantic processing of the CloudEvent, typically resulting in a change to the value of the `data` attribute, then it may need to be considered a distinct "event source" from the original event source. And as such, it is expected that CloudEvents attributes related to the event producer (such as `source` and `id`) would be changed from the incoming CloudEvent.

Producers may add identity extension attributes for correlation and routing (B3.12).

A missing REQUIRED attribute is refused by the producer's SDK when it sends, in the Go SDK at v2.16.2. `Send` runs any defaulters configured on the client, then validates the event, and returns the error without sending:

Source: https://github.com/cloudevents/sdk-go/blob/v2.16.2/v2/client/client.go (read 2026-12-04) (quoted as B3.31)

> if err = e.Validate(); err != nil {

> // Event has been defaulted and validated, record we are going to perform send.

Validation records an empty `source` as an error, and notes that the uniqueness of `id` cannot be checked:

Source: https://github.com/cloudevents/sdk-go/blob/v2.16.2/v2/event/eventcontext_v1.go (read 2026-12-04) (quoted as B3.32, B3.33)

> source := strings.TrimSpace(ec.Source.String())
> if source == "" {
> errors["source"] = fmt.Errorf("REQUIRED")

> // no way to test "MUST be unique within the scope of the producer"

Other SDKs were not examined.

**Tying a run to a producer.** No run or session concept. The primer discourages using `id` for anything beyond uniqueness:

Source: https://raw.githubusercontent.com/cloudevents/spec/ce@v1.0.2/cloudevents/primer.md (quoted as B3.14)

> for the purposes of this CloudEvent attribute those meanings are not relevant and therefore using `id` for some other purpose beyond uniqueness checking is out of scope of the specification and not recommended.

**Identity and a tenant-like key.** No tenant attribute. The spec's own `subject` example puts a tenant inside the `source` URI path (`https://example.com/storage/tenant/container`, B3.29), i.e. one thing, by example only. The primer separates a source from its source-type, with staging/test instances as distinct sources:

Source: https://raw.githubusercontent.com/cloudevents/spec/ce@v1.0.2/cloudevents/primer.md (quoted as B3.15)

> A _source_ is a specific instance of a source-type which allows for staging and test instances. Open source software of a specific _source-type_ may be deployed by multiple companies or providers.

**Stated why.**
- Issue #331 (opened by `duglin`, COLLABORATOR; listed admin in OWNERS):

  Source: https://github.com/cloudevents/spec/issues/331 (quoted as B3.19)

  > Right now the spec says that it: `MUST be unique within the scope of the producer` but what constitutes the "producer" could vary and there was a discussion around how combining the `source` and `eventID` properties should produce a globally unique value - but the spec doesn't say this.

- `duglin` on PR #391, on keeping `id` narrow:

  Source: https://github.com/cloudevents/spec/pull/391#issuecomment-474824534 (quoted as B3.20, B3.21)

  > we shouldn't be too prescriptive on things otherwise it'll limit how our spec can be used

  > I think id being unique for all CEs per source is clear and sufficient for what it's trying to do - just provide a unique ID for the stream of CEs from this source. It is not meant to uniquely identify anything else, like the occurrence or "subject"

- `duglin` reporting the working group's decision:

  Source: https://github.com/cloudevents/spec/pull/391#issuecomment-484138670 (quoted as B3.22)

  > On last week's call we discussed this a bit and the overall consensus of the group is that `id` + `source` should be sufficient for uniqueness. There didn't appear to be a desire to add `type` into the mix. However, there was a brief discussion around how using non-unique `source` values could lead to duplicates - so a value like `producer` would not be wise, but a DNS name or UUID would be.

- PR author `alanconway` (CONTRIBUTOR) on the intent:

  Source: https://github.com/cloudevents/spec/pull/391#issuecomment-468778709 (quoted as B3.26)

  > 2. Producer identifiers (i.e. "source" attribute) MUST be unique in a wider context that I'm calling the "application". We don't define how that's accomplished, but we give examples of standard URL and URN options, as well as simple application-defined strings or paths.

  The merged text kept unique `source` as a MAY (B3.4), not his MUST. PR merged 2019-05-16: "Approved on the 5/16 call" (B3.27).

**Inferred why.**
- Inferred: the final text puts the MUST on the pair (`source` + `id`) and only a MAY on a unique `source` because of the dissent below: a producer cannot see the whole application.

**Constraints behind the choice.**
- Producers may be external to the source and act on its behalf (B3.7, B3.16); an intermediary that processes an event's meaning may need to be treated as a new source (B3.17).
- The spec leaves how uniqueness is guaranteed out of scope (B3.13).
- Inferred: there is no central registry of sources; the spec offers UUIDs, URNs and DNS authorities instead (B3.4).
- Guarantees, failure model and history beyond the working-group discussion quoted under "Costs and dissent": not examined.

**Costs and dissent.**
- `cneijenhuis` (CONTRIBUTOR) argued that a producer cannot be made responsible for uniqueness across the application:

  Source: https://github.com/cloudevents/spec/pull/391#issuecomment-468190051 (quoted as B3.23, B3.24)

  > How can the IoT device (the event producer) know whether there is another IoT device with the same `source`, or not? It can't. The responsibility to configure all IoT devices correctly does not lie with the IoT device itself.

  > All the event producer can do is to promise that it'll be unique within their scope. You can not make the event producer responsible for the whole application, because the event producer likely isn't in charge of it.

  Source: https://github.com/cloudevents/spec/pull/391#issuecomment-470106065 (quoted as B3.25)

  > But putting a MUST into the spec is a pretty high bar. I fear the effect is that event producers will have to jump through additional hoops to comply with such a MUST, despite them (in many situations) having little control over the application as a whole.

  His examples in the same comment include a producer restored from backup: "An event producer is restored from backup, with old data. How is the event producer supposed to know which id's have already been sent?" (B3.30)
- `evankanderson` (CONTRIBUTOR) and `n3wscott` (MEMBER) argued for `type` + `source` + `id`; the group declined (B3.22).

**Areas this comparable does not speak to.**
- Producer version, instance, environment; restart or run ids; a tenant attribute.

### B4. Sentry (develop docs at sentry-docs commit cb071ae4a65d; sentry-python 3.0.2)

Sources at `getsentry/sentry-docs@cb071ae4a65d`: `develop-docs/sdk/foundations/envelopes/event-payloads/index.mdx`, `.../event-payloads/sdk.mdx`, `develop-docs/sdk/foundations/envelopes/index.mdx`, `develop-docs/sdk/telemetry/sessions/index.mdx` (spec_version 1.7.1, stable), `docs/concepts/key-terms/dsn-explainer.mdx`, `docs/concepts/key-terms/environments/index.mdx`, `docs/platforms/python/configuration/releases.mdx`, `docs/product/releases/index.mdx`. `getsentry/sentry-python@3.0.2`: `sentry_sdk/client.py`, `utils.py`. Read 2026-12-04. Speaker for all: Sentry's own documentation and SDK (no individual author identified).

**What it does.**
**What a producer states.** Required on an event: `event_id`, `timestamp`, `platform`, the three attributes under the doc's "Required Attributes" heading:

Source: https://raw.githubusercontent.com/getsentry/sentry-docs/cb071ae4a65d0b1ada644131fc6f4c20dd285213/develop-docs/sdk/foundations/envelopes/event-payloads/index.mdx (quoted as B4.39)

> The following attributes are required for all events.

Release, environment, server name and dist are optional, "highly encouraged":

Source: https://raw.githubusercontent.com/getsentry/sentry-docs/cb071ae4a65d0b1ada644131fc6f4c20dd285213/develop-docs/sdk/foundations/envelopes/event-payloads/index.mdx (quoted as B4.2; `event_id`, B4.3, B4.4; `server_name`, B4.5, B4.6; `dist`, B4.7)

> _Required_. Hexadecimal string representing a uuid4 value. The length is exactly 32 characters. Dashes are not allowed. Has to be lowercase.

> Additionally, there are several optional values which Sentry recognizes and are highly encouraged:

> : Identifies the host from which the event was recorded.

> : The release version of the application. **Release versions must be unique across all projects in your organization**. This value can be the git SHA for the given project, or a product identifier with a semantic version (suggested format `my-project-name@1.0.0`).

> Distributions are used to disambiguate build or deployment variants of the same release of an application.

> : The environment name, such as `production` or `staging`. The default value should be `production`.

The SDK describes itself, with `name` and `version` required within the `sdk` interface:

Source: https://raw.githubusercontent.com/getsentry/sentry-docs/cb071ae4a65d0b1ada644131fc6f4c20dd285213/develop-docs/sdk/foundations/envelopes/event-payloads/sdk.mdx (quoted as B4.9)

> : **Required**. The name of the SDK. The format is `entity.ecosystem[.flavor]` where _entity_ identifies the developer of the SDK, _ecosystem_ refers to the programming language or platform where the SDK is to be used and the optional _flavor_ is used to identify standalone SDKs that are part of a major ecosystem.

Defaults in sentry-python 3.0.2: environment from `SENTRY_ENVIRONMENT` else `"production"`; server name from the host; release guessed:

Source: https://raw.githubusercontent.com/getsentry/sentry-python/3.0.2/sentry_sdk/client.py (quoted as B4.27, B4.28)

> if rv["environment"] is None: rv["environment"] = os.environ.get("SENTRY_ENVIRONMENT") or "production"

> if rv["server_name"] is None and hasattr(socket, "gethostname"): rv["server_name"] = socket.gethostname()

Source: https://raw.githubusercontent.com/getsentry/sentry-docs/cb071ae4a65d0b1ada644131fc6f4c20dd285213/docs/platforms/python/configuration/releases.mdx (quoted as B4.24)

> If you do not set `release` in `init()`, the Sentry SDK will try to guess it. The SDK will first check for the environment variable, `SENTRY_RELEASE`. If this environment variable is not set, the SDK will then check if a Git repository is present and, if so, will take the Git SHA from the latest commit.

**Uniqueness and coordination.** Event ids are client-generated UUIDv4 (B4.2). Release uniqueness across an organisation is stated as a "must" in the docs (B4.5) but is the user's job to choose; Sentry recommends a project-specific prefix (B4.23) and creates a release entity on first sight of an unknown value:

Source: https://raw.githubusercontent.com/getsentry/sentry-docs/cb071ae4a65d0b1ada644131fc6f4c20dd285213/docs/product/releases/index.mdx (quoted as B4.26, B4.25)

> But if you don't, Sentry will automatically create a release entity in the system the first time it sees an event with that release identifier.

> Each release links to one or more projects. If a release has multiple projects, Sentry will duplicate the release data in relation to each one.

Sentry's server keeps one release per organisation and version string. Its database makes the pair unique, and when creating a release collides with an existing one, the server fetches that release and links the project to it:

Source: https://github.com/getsentry/sentry/blob/26.11.0/src/sentry/models/release.py (read 2026-12-04; `26.11.0` was the latest release that day) (quoted as B4.41, B4.42)

> unique_together = (("organization", "version"),)

> except IntegrityError:
>     metric_tags["created"] = "false"
>     release = cls.objects.get(
>         organization_id=project.organization_id, version=version
>     )

So two projects that send the same release string share one release entity (B4.25, B4.26, B4.41, B4.42). The constraint keeps one row per name. It does not refuse a second application that picks a name already in use, or tell either sender, so two applications' releases are merged silently (Inferred from B4.42). Before creating a release, the same function also looks for one named with the project's slug as a prefix; that path was not followed. Environments are created on first sight too (B4.21). There is no instance id in the event payload beyond `server_name`.

**A component inside an application.** Two levels. Separate services or app components get separate projects, hence separate DSNs (B4.17). Within one process, the SDK's integrations and packages are listed, and a layered SDK names its layer:

Source: https://raw.githubusercontent.com/getsentry/sentry-docs/cb071ae4a65d0b1ada644131fc6f4c20dd285213/docs/concepts/key-terms/dsn-explainer.mdx (quoted as B4.17)

> Each Sentry project has its own unique DSN. If your application consists of multiple components or services, you'll typically create separate projects for each component, each with their own DSN.

Source: https://raw.githubusercontent.com/getsentry/sentry-docs/cb071ae4a65d0b1ada644131fc6f4c20dd285213/develop-docs/sdk/foundations/envelopes/event-payloads/sdk.mdx (quoted as B4.11, B4.10)

> : _Optional_. A list of names identifying enabled integrations. The list should have all enabled integrations, including default integrations. Default integrations are included because different SDK releases may contain different default integrations.

> When events come out of the native layer, it's important to distinguish from the stand-alone native SDK. We do that by appending the top SDK to the end of the native SDK name.

`logger` (optional) names the logger that created the record (B4.8). The SDK may also list the packages it brought in:

Source: https://raw.githubusercontent.com/getsentry/sentry-docs/cb071ae4a65d0b1ada644131fc6f4c20dd285213/develop-docs/sdk/foundations/envelopes/event-payloads/sdk.mdx (quoted as B4.12)

> : _Optional_. A list of packages that were installed as part of this SDK or the activated integrations.

All are per-event; there is no declaration.

**Names that stay distinct downstream.** Sentry has a fixed schema, not producer-defined tables, so the question applies only to release and environment names. Releases are org-wide, prefixed by recommendation (B4.5, B4.23). Environments are org-wide names with per-project settings:

Source: https://raw.githubusercontent.com/getsentry/sentry-docs/cb071ae4a65d0b1ada644131fc6f4c20dd285213/docs/concepts/key-terms/environments/index.mdx (quoted as B4.20)

> Environments are unique to each organization. Environment settings, however, are defined per project since you can hide environments per project.

**Where identity is stated and who supplies it.** At SDK init (options), stamped by the client on each event that lacks it:

Source: https://raw.githubusercontent.com/getsentry/sentry-python/3.0.2/sentry_sdk/client.py (quoted as B4.29)

> for key in "release", "environment", "server_name", "dist": if event.get(key) is None and self.options[key] is not None: event[key] = str(self.options[key]).strip()

The project is carried by the DSN, which is configuration, and selects the URL endpoint:

Source: https://raw.githubusercontent.com/getsentry/sentry-docs/cb071ae4a65d0b1ada644131fc6f4c20dd285213/docs/concepts/key-terms/dsn-explainer.mdx (quoted as B4.15, B4.16)

> A DSN tells a Sentry SDK where to send events so the events are associated with the correct project.

> `{PROTOCOL}://{PUBLIC_KEY}:{SECRET_KEY}@{HOST}{PATH}/{PROJECT_ID}`

Source: https://raw.githubusercontent.com/getsentry/sentry-docs/cb071ae4a65d0b1ada644131fc6f4c20dd285213/develop-docs/sdk/foundations/envelopes/event-payloads/index.mdx (quoted as B4.1)

> Events are packed into [envelopes](/sdk/foundations/envelopes/) and are sent to the `/api/{PROJECT_ID}/envelope/` API endpoint.

Envelope headers can repeat the DSN and the SDK info for every item (both "recommended"):

Source: https://raw.githubusercontent.com/getsentry/sentry-docs/cb071ae4a65d0b1ada644131fc6f4c20dd285213/develop-docs/sdk/foundations/envelopes/index.mdx (quoted as B4.14, B4.13)

> : *String, recommended.* An envelope can be self authenticated. This means that the envelope has all the information necessary to be sent to sentry. In this case the full DSN must be stored in this key.

> : *Object, recommended.* This can carry the same payload as the [`sdk` interface](/sdk/foundations/transport/event-payloads/sdk/) in the event payload but can be carried for all events. This means that SDK information can be carried for minidumps, session data and other submissions.

Platform involvement: the release may be guessed from CI/hosting environment variables (B4.24); `server_name` from the OS (B4.28).

**Tying a run to a producer.** Sessions carry a client-generated `sid` (OPTIONAL) and fix `release` (REQUIRED) and `environment` (OPTIONAL) in immutable `attrs`; `did` is a user or device id, not a producer id:

Source: https://raw.githubusercontent.com/getsentry/sentry-docs/cb071ae4a65d0b1ada644131fc6f4c20dd285213/develop-docs/sdk/telemetry/sessions/index.mdx (quoted as B4.30, B4.31, B4.32, B4.33, B4.34)

> | `sid` | String | **OPTIONAL** | 1.0.0 | Session ID (UUID, client-generated). **MAY** be skipped if initial state is `exited`. |

> | `did` | String | **OPTIONAL** | 1.0.0 | Distinct ID (device or user ID). Automatically hashed before storage. |

> | `release` | String | **REQUIRED** | 1.0.0 | Release version (suggested format: `my-project-name@1.0.0`). |

> | `environment` | String | **OPTIONAL** | 1.0.0 | Environment name. |

> SDKs **MUST NOT** change session attributes (`did`, `started`, or any `attrs` fields) in subsequent updates. Only `status`, `duration`, and `errors` **MAY** change.

A session is either the whole application run or one request:

Source: https://raw.githubusercontent.com/getsentry/sentry-docs/cb071ae4a65d0b1ada644131fc6f4c20dd285213/develop-docs/sdk/telemetry/sessions/index.mdx (quoted as B4.35)

> - **User-mode** _(application-mode)_ — A single session spans the full application run. Typical for mobile apps, desktop apps, CLI tools, and browser sessions. Session duration is meaningful. - **Server-mode** _(request-mode)_ — Each HTTP request or RPC call is a separate session.

The session reaches its project through the DSN of the envelope (Inferred: the session payload has no project field). A `sid` alone tells a consumer nothing about the producer; release and environment come from `attrs`.

**Identity and a tenant-like key.** Two readings. The project (in the DSN and URL) is the scope key; release and environment are attributes of the data:

Source: https://raw.githubusercontent.com/getsentry/sentry-docs/cb071ae4a65d0b1ada644131fc6f4c20dd285213/docs/concepts/key-terms/environments/index.mdx (quoted as B4.19, B4.22)

> Use projects to separate different services or applications, and environments to separate different environments or release stages within each.

> A release by itself is not associated with an environment but can be deployed to different environments.

But the project is itself the service identity in Sentry's model (B4.17): one DSN per component makes the scope key and the producer identity coincide at the project level (Inferred).

**Stated why.**
- One project per component (B4.18):

  Source: https://raw.githubusercontent.com/getsentry/sentry-docs/cb071ae4a65d0b1ada644131fc6f4c20dd285213/docs/concepts/key-terms/dsn-explainer.mdx (quoted as B4.18)

  > This approach allows you to: - Scope errors to specific parts of your application - Set up distributed tracing to follow requests across your frontend and backend - Assign responsibility to specific teams

- Release prefix: behaviour depends on it (B4.23):

  Source: https://raw.githubusercontent.com/getsentry/sentry-docs/cb071ae4a65d0b1ada644131fc6f4c20dd285213/docs/platforms/python/configuration/releases.mdx (quoted as B4.23)

  > We recommend that your release is prefixed with a project-specific package identifier (such as `"mypackage@1.0.0"`). The behavior of a few features depends on whether a project is using semantic or time-based versioning including the `"mypackage@"` prefix: - Regression detection - Data filtering by `release:latest`

- Sessions: release health (B4.36); `init` lets the server skip deduplication (B4.37); additive server model (B4.38):

  Source: https://raw.githubusercontent.com/getsentry/sentry-docs/cb071ae4a65d0b1ada644131fc6f4c20dd285213/develop-docs/sdk/telemetry/sessions/index.mdx (quoted as B4.36, B4.38)

  > Sessions allow Sentry to track the health of releases by monitoring when applications start, end, crash, or encounter errors.

  > Sentry's session system uses hourly buckets of pre-materialized data. Session updates are immediately materialized into the correct bucket on arrival. This means the protocol is **additive only** — the client **MUST** store the entire session state and send it with each update.

- Integrations listed including defaults: "because different SDK releases may contain different default integrations" (B4.11).
- Why release names must be unique across the organisation: **No stated rationale found**. Looked in the event payload doc, the Python releases page, the product releases index, and one GitHub search of `getsentry/sentry-docs` issues.

**Inferred why.**
- Inferred: org-wide release uniqueness follows from releases being organisation-level entities linked to many projects (B4.25).

**Constraints behind the choice.**
- The DSN is a write-only key per project: "DSNs are safe to keep public because they only allow submission of new events and related event data; they do not allow read access to any information." (B4.40)
- Release health is computed from client-driven sessions into hourly buckets (B4.38).
- Inferred: Sentry is a hosted service with many organisations, and the event schema is Sentry's, so producers do not define names that could collide.
- Guarantees, failure model and history: not examined, beyond the public, write-only DSN (B4.40).

**Costs and dissent.**
- None found in the sources read; GitHub issue history beyond one search was not examined.

**Areas this comparable does not speak to.**
- Producer-defined table or schema names (Sentry's schema is fixed).
- An instance id distinct from host name.

## C. Data pipelines

### C1. Apache Kafka 4.4.0 (producer `client.id`, producer id, `transactional.id`, Kafka Streams `application.id`)

**What it does.**

- **What a producer states: `client.id`, which is optional free text for server-side logging.** Its configured default is the empty string.

  Source: https://raw.githubusercontent.com/apache/kafka/4.4.0/clients/src/main/java/org/apache/kafka/clients/CommonClientConfigs.java (read 2026-12-04) (quoted as C1.1)

  > An id string to pass to the server when making requests. The purpose of this is to be able to track the source of requests beyond just ip/port by allowing a logical application name to be included in server-side request logging.

  Source: https://raw.githubusercontent.com/apache/kafka/4.4.0/clients/src/main/java/org/apache/kafka/clients/producer/ProducerConfig.java (read 2026-12-04) (quoted as C1.2, C1.3, C1.4)

  > .define(CLIENT_ID_CONFIG, Type.STRING, "", Importance.MEDIUM, CommonClientConfigs.CLIENT_ID_DOC)

- **The producer fills in `client.id` when it is unset, and that default is unique only within the process.** It becomes `producer-` followed by the `transactional.id`, or by the next value of a static counter starting at 1:

  > refinedClientId = "producer-" + (transactionalId != null ? transactionalId : PRODUCER_CLIENT_ID_SEQUENCE.getAndIncrement());

  > private static final AtomicInteger PRODUCER_CLIENT_ID_SEQUENCE = new AtomicInteger(1);

  Inferred: the counter is a `static` field, so it is distinct only among producers in one JVM (one class loader). Two processes that both leave `client.id` unset each send `producer-1`. No source read says the broker checks `client.id` for uniqueness.

- **Identity beside an authenticated principal: two identities, kept apart and combined for quotas.** The handbook names the user principal, which the broker chooses, and the client-id, which the client application chooses:

  Source: https://raw.githubusercontent.com/apache/kafka/4.4.0/docs/design/design.md (read 2026-12-04) (quoted as C1.5, C1.35)

  > The identity of Kafka clients is the user principal which represents an authenticated user in a secure cluster. In a cluster that supports unauthenticated clients, user principal is a grouping of unauthenticated users chosen by the broker using a configurable `PrincipalBuilder`. Client-id is a logical grouping of clients with a meaningful name chosen by the client application. The tuple (user, client-id) defines a secure logical group of clients that share both user principal and client-id.

  Inferred: the principal plays the part of a tenant-like key here. The handbook uses "multi-tenant" only in the quota rationale (C1.6).

- **Uniqueness and coordination: the broker assigns a producer id (PID).** At the pin, the handbook says so:

  > To achieve this, the broker assigns each producer an ID and deduplicates messages using a sequence number that is sent by the producer along with every message.

  KIP-98 (2017) adds that the PID is hidden from users and new for every producer instance, so idempotence holds within one session only:

  Source: https://cwiki.apache.org/confluence/pages/viewpage.action?pageId=66854913 (KIP-98, read 2026-12-04; checked against `kafka-KIP-98.txt`) (quoted as C1.7, C1.8, C1.13)

  > Every new producer will be assigned a unique PID during initialization. The PID assignment is completely transparent to users and is never exposed by clients.

  > Further, since each new instance of a producer is assigned a new, unique, PID, we can only guarantee idempotent production within a single producer session.

  > If no TransactionalId is specified in the configuration, a fresh PID is assigned, and the producer only enjoys idempotent semantics and transactional semantics within a single session.

  The mechanism by which 4.4.0 allocates PIDs was not checked. The design document's "using zookeeper" (C1.20) describes 2017.

  At the 4.4.0 pin a running producer can be given a new PID without becoming a new instance. An idempotent producer whose epoch has reached its maximum drops its PID and asks the broker for another. Under transaction version 2 every transaction bumps the epoch, and an overflow returns a new PID:

  Source: https://raw.githubusercontent.com/apache/kafka/4.4.0/clients/src/main/java/org/apache/kafka/clients/producer/internals/TransactionManager.java (read 2026-12-04) (quoted as C1.42, C1.43)

  > if (this.producerIdAndEpoch.epoch == Short.MAX_VALUE) {
  >     resetIdempotentProducerId();

  > // When Transaction Version 2 is enabled, the end txn request 5+ is used,
  > // it mandates bumping the epoch after every transaction.
  > // If the epoch overflows, a new producerId is returned with epoch set to 0.

  Inferred from C1.42 and C1.43: KIP-98's "within a single producer session" (C1.8) bounds the guarantee, not the PID's lifetime, and one producer instance may hold more than one PID over its life. How often a producer reaches the epoch's maximum in practice was not checked (Unverified).

  The handbook's sentence (C1.35) describes the idempotent delivery option. At the 4.4.0 pin idempotence is on by default and can be turned off, explicitly or, unless explicitly enabled, by conflicting settings (`ProducerConfig.java`, not quoted). The producer creates its transaction manager, the part that asks the broker for a PID, only when idempotence is on:

  Source: https://raw.githubusercontent.com/apache/kafka/4.4.0/clients/src/main/java/org/apache/kafka/clients/producer/ProducerConfig.java (read 2026-12-04) (quoted as C1.52)

  > Idempotence is enabled by default if no conflicting configurations are set.

  Source: https://raw.githubusercontent.com/apache/kafka/4.4.0/clients/src/main/java/org/apache/kafka/clients/producer/KafkaProducer.java (read 2026-12-04) (quoted as C1.53)

  > TransactionManager transactionManager = null;
  >
  > if (config.getBoolean(ProducerConfig.ENABLE_IDEMPOTENCE_CONFIG)) {

  Inferred from C1.53 and from `TransactionManager.java` (C1.42's source), where the PID requests are built: a producer with idempotence turned off asks for no PID, so "Every new producer will be assigned a unique PID" (C1.7) holds for the default, idempotent producer, not for every configuration.

  What the PID buys is deduplication of the producer's own retries, not of a record the application sends again:

  Source: https://kafka.apache.org/44/javadoc/org/apache/kafka/clients/producer/KafkaProducer.html (read 2026-12-04; the Javadoc for 4.4) (quoted as C1.57, C1.58)

  > In particular producer retries will no longer introduce duplicates.

  > To take advantage of the idempotent producer, it is imperative to avoid application level re-sends since these cannot be de-duplicated.

  Inferred from C1.57 and C1.58: the guarantee within a session (C1.8) covers the producer's own retries; a record the application sends again is not deduplicated, whatever PID the producer holds.

- **A user-chosen identity that lasts across restarts: `transactional.id`. A duplicate claim fences the older instance.** At the pin, the producer's Javadoc says the id "should" be unique per producer instance, and that it would typically come from a shard id:

  Source: https://raw.githubusercontent.com/apache/kafka/4.4.0/clients/src/main/java/org/apache/kafka/clients/producer/KafkaProducer.java (read 2026-12-04) (quoted as C1.36, C1.37, C1.38)

  > It would typically be derived from the shard identifier in a partitioned, stateful, application.

  > As such, it should be unique to each producer instance running within a partitioned application.

  > @throws ProducerFencedException if another producer with the same transactional.id is active

  That line is from the Javadoc of `beginTransaction()`. The Javadocs of `sendOffsetsToTransaction`, `commitTransaction` and `abortTransaction` each give the same exception:

  Source: https://raw.githubusercontent.com/apache/kafka/4.4.0/clients/src/main/java/org/apache/kafka/clients/producer/KafkaProducer.java (quoted as C1.61)

  > @throws ProducerFencedException fatal error indicating another producer with the same transactional.id is active

  The Javadoc of `send` does not list the exception among those it throws, but its text says a transactional send can finish with it, that a failed send's exception is thrown by `commitTransaction`, and that a fatal error leaves the producer defunct:

  Source: https://raw.githubusercontent.com/apache/kafka/4.4.0/clients/src/main/java/org/apache/kafka/clients/producer/KafkaProducer.java (read 2026-12-04) (quoted as C1.62, C1.63, C1.64)

  > if a transactional send finishes with a {@link ProducerFencedException}, a {@link org.apache.kafka.common.errors.OutOfOrderSequenceException},

  > the final {@link #commitTransaction()} call will fail and throw the exception from the last failed send.

  > Fatal errors cause the producer to enter a defunct state in which future API calls will continue to raise

  KIP-98 states the requirement on the application ("we require") and the fencing:

  Source: https://cwiki.apache.org/confluence/pages/viewpage.action?pageId=66854913 (quoted as C1.9, C1.11, C1.12)

  > To achieve this, we require that the application provides a unique id which is stable across all sessions of the application.

  > Exactly one active producer with a given TransactionalId. This is achieved by fencing off old generations when a new instance with the same TransactionalId comes online.

  > Bumps up the epoch of the PID, so that the any previous zombie instance of the producer is fenced off and cannot move forward with its transaction.

  The setting is optional and has no value by default:

  Source: https://raw.githubusercontent.com/apache/kafka/4.4.0/clients/src/main/java/org/apache/kafka/clients/producer/ProducerConfig.java (quoted as C1.22, C1.23)

  > The TransactionalId to use for transactional delivery. This enables reliability semantics which span multiple producer sessions since it allows the client to guarantee that transactions using the same TransactionalId have been completed prior to starting any new transactions. If no TransactionalId is provided, then the producer is limited to idempotent delivery.

  > By default the TransactionId is not configured, which means transactions cannot be used.

- **A duplicate claim on the consumer side.** Static group membership (`group.instance.id`) also acts on a duplicate, and which instance loses depends on the group protocol:

  Source: https://raw.githubusercontent.com/apache/kafka/4.4.0/docs/design/design.md (quoted as C1.39)

  > If you accidentally configure duplicate ids for different instances, a fencing mechanism on broker side will inform your duplicate client to shutdown immediately

  The handbook does not say which of the two is the duplicate. At the 4.4.0 pin the group coordinator decides by protocol. Where both the joining member and the one holding the id use the newer `consumer` protocol, the joining member is refused until the holder has left; otherwise the joining member replaces the holder, and the holder's later requests are refused as fenced. The Streams group path makes the same check (not quoted):

  Source: https://raw.githubusercontent.com/apache/kafka/4.4.0/group-coordinator/src/main/java/org/apache/kafka/coordinator/group/GroupMetadataManager.java (read 2026-12-04) (quoted as C1.47, C1.48, C1.49)

  > // If both the rejoining static member and the existing static member use the consumer
  > // protocol, replace the previous instance iff the previous member had sent a leave group.

  > if (member.memberEpoch() != LEAVE_GROUP_STATIC_MEMBER_EPOCH) {
  >     // The new member can't join.

  > throw Errors.FENCED_INSTANCE_ID.exception("Static member " + receivedMemberId + " with instance id "
  >     + receivedInstanceId + " was fenced by member " + member.memberId() + ".");

  The consumer's default group protocol at the pin is the classic one, and a classic group fences the replaced member at once:

  Source: https://raw.githubusercontent.com/apache/kafka/4.4.0/clients/src/main/java/org/apache/kafka/clients/consumer/ConsumerConfig.java (read 2026-12-04) (quoted as C1.50)

  > public static final String DEFAULT_GROUP_PROTOCOL = GroupProtocol.CLASSIC.name().toLowerCase(Locale.ROOT);

  Source: https://raw.githubusercontent.com/apache/kafka/4.4.0/group-coordinator/src/main/java/org/apache/kafka/coordinator/group/classic/ClassicGroup.java (read 2026-12-04) (quoted as C1.51)

  > // Fence potential duplicate member immediately if someone awaits join/sync future.

  Inferred from C1.47 to C1.51: with the default classic protocol the newer instance displaces the older, as with a `transactional.id`; where both use the `consumer` protocol, the newer is refused while the older still holds the id.

- **An application made of many clients: Kafka Streams `application.id` is required, has no default, and is used as a prefix.** Its uniqueness is a requirement on the user ("Must be unique", "must have a unique ID"). No source read shows the cluster enforcing it, or what happens when two applications share one id (Unverified).

  Source: https://raw.githubusercontent.com/apache/kafka/4.4.0/streams/src/main/java/org/apache/kafka/streams/StreamsConfig.java (read 2026-12-04) (quoted as C1.24, C1.25)

  > An identifier for the stream processing application. Must be unique within the Kafka cluster. It is used as 1) the default client-id prefix, 2) the group-id for membership management, 3) the changelog topic prefix.

  > .define(APPLICATION_ID_CONFIG, // required with no default value

  Construction fails without it. The `KafkaStreams` constructor builds a `StreamsConfig` from the properties it is given, and parsing a configuration throws when a required setting with no default is missing. The path between the two, through `StreamsConfig` and `AbstractConfig`, was traced at the pin and is not quoted:

  Source: https://raw.githubusercontent.com/apache/kafka/4.4.0/streams/src/main/java/org/apache/kafka/streams/KafkaStreams.java (read 2026-12-04) (quoted as C1.59)

  > this(topology, new StreamsConfig(props));

  Source: https://raw.githubusercontent.com/apache/kafka/4.4.0/clients/src/main/java/org/apache/kafka/common/config/ConfigDef.java (read 2026-12-04) (quoted as C1.60)

  > throw new ConfigException("Missing required configuration \"" + key.name + "\" which has no default value.");

  Source: https://raw.githubusercontent.com/apache/kafka/4.4.0/docs/streams/developer-guide/config-streams.md (read 2026-12-04) (quoted as C1.26, C1.29, C1.28)

  > (Required) The application ID. Each stream processing application must have a unique ID. The same ID must be given to all instances of the application.

  > If you don't set `client.id`, Kafka Streams sets it to `<application.id>-<random-UUID>`.

  The application-level name is supplied by the user and shared by every instance. Each instance's `client.id` defaults to that name plus a random UUID, new at every start, and each internal client's id is derived from it (the table of `<client.id>-StreamThread-<threadIdx>-consumer` and so on in `config-streams.md`).

- **Version in the identity.** The Streams guide suggests changing `application.id` when the application is updated:

  > When an application is updated, the `application.id` should be changed unless you want to reuse the existing data in internal topics and state stores.

- **Names that stay distinct downstream.** Inferred: none of the Kafka sources read describes a producer namespace on topic names, or a broker check that ties a topic to a producer or a schema. The only prefixing found is Streams' prefix on its own internal topics (C1.24). Schema Registry is a separate Confluent product, not part of Apache Kafka. Its default subject strategy derives the schema subject from the topic, so the schemas registered for one topic's records are checked for compatibility under one subject (vendor docs, unpinned `current`; Inferred from C1.31 and C1.32):

  Source: https://docs.confluent.io/platform/current/schema-registry/fundamentals/serdes-develop/index.html (read 2026-12-04) (quoted as C1.31, C1.32)

  > Derives the subject name from the topic name. This strategy is the default.

  > It implicitly requires all messages in the same topic to conform to the same schema, because a new record type could break compatibility checks on the topic.

  The same page's comparison table qualifies "the same schema". Under TopicNameStrategy it answers "Yes" to the first row quoted below, and the second quotation is its answer to "A single topic can have multiple record types". The page names schema references as the way to put several event types in one topic:

  Source: https://docs.confluent.io/platform/current/schema-registry/fundamentals/serdes-develop/index.html (read 2026-12-04) (quoted as C1.44, C1.45, C1.46)

  > A single topic can have multiple schemas for the same record type, such as during schema evolution

  > Not generally, because a new record type could break Schema Registry compatibility checks on the topic.

  > Use schema references to combine multiple event types in the same topic and still maintain subject-topic constraints.

  The check is made on schemas when they are registered, not on records. A subject's compatibility check can be turned off, and a Confluent broker checks a record's schema id only on a topic that turns this on, which is off by default. Even then it checks that the id is registered under a valid subject, not the data:

  Source: https://docs.confluent.io/platform/current/schema-registry/fundamentals/schema-evolution.html (read 2026-12-04; unpinned) (quoted as C1.54)

  > NONE compatibility type means schema compatibility checks are disabled.

  Source: https://docs.confluent.io/platform/current/schema-registry/schema-validation.html (read 2026-12-04; unpinned) (quoted as C1.55, C1.56)

  > Schema ID Validation doesn’t inspect the data. It checks that Schema Registry lists the schema ID from the wire format under a valid subject.

  > Value schema validation and key schema validation are independent. You can enable either or both. Both default to false.

  Inferred from C1.54 to C1.56: with the defaults, two producers can write records with different schemas, or with none, to one topic; what is refused is an incompatible schema registered under the topic's subject. The broker-side check is described for Confluent Platform's brokers, not Apache Kafka's.

**Stated why.**

- *`client.id`*: to track requests "beyond just ip/port" in server-side logs (C1.1, Kafka's configuration docs). *Quotas on (user, client-id)*, from the handbook's "Why are quotas necessary?":

  Source: https://raw.githubusercontent.com/apache/kafka/4.4.0/docs/design/design.md (quoted as C1.6)

  > Having quotas protects against these issues and is all the more important in large multi-tenant clusters where a small set of badly behaved clients can degrade user experience for the well behaved ones.

- *A user-supplied `transactional.id` mapped to a PID the broker generates.* The reason is in the design document that KIP-98 links: "The design details are presented in a separate document" (C1.41). The KIP page's metadata line reads "Created by Apurva Mehta" (C1.33). The export carries no author line, so its authorship is taken from the KIP that links it. Its section "Rejected Alternatives / On TransactionalIds and PIDs" opens:

  Source: https://docs.google.com/document/d/1Sc8qlnc3K1OlOmDhs8YHZrndyvnFzZs2IAmklJ4wWJE/export?format=txt (read 2026-12-04) (quoted as C1.40, C1.14, C1.15, C1.16, C1.17, C1.18, C1.19, C1.20, C1.10)

  > There have been multiple questions about the notions of TransactionalId and PID: about whether we need both, and if we need both, then can we generate the PID from the TransactionalId by some hash function on the client

  > The reason we went with a user-provided TransactionalId that maps to a broker-generated PID is the following:

  > A persistent identifier for a producer is essential for transactions to be recoverable across producer sessions. For a generated identifier, the application must be responsible for its persistence. In some cases, this is quite difficult.

  > This leads to a “bootstrapping problem” in which two instances of the same task (say one of them is a zombie) may both try to generate the identifier at the same time. We cannot let them both succeed since we can only have one writer for each task.

  > In any case, it seemed much simpler for the task to simply derive its transactional identifier from the taskId itself.

  > Authorizing a principal for a given TransactionalId gives them access to write to the transaction log using that TransactionalId.

  > We chose not to use the externally created TransactionalId directly in the message set because size is a premium.

  > We chose to generate the PID on the broker using zookeeper versus doing a static hash of TransactionalId to PID on the producer because we did not want to risk collisions. When PIDs collide, one producer will fence the other off, and the only solution would be to restart one of the producers with a new TransactionalId with the hope that it doesn’t clash either. This failure mode is non intuitive and potentially hard to fix.

  > While there may be a 1-1 mapping between an TransactionalId and the internal PID, the main difference is the the TransactionalId is provided by users, and is what enables idempotent guarantees across producers sessions described below.

- *Streams `application.id`* (Kafka project docs):

  Source: https://raw.githubusercontent.com/apache/kafka/4.4.0/docs/streams/developer-guide/config-streams.md (quoted as C1.27)

  > This ID is used in the following places to isolate resources used by the application from others:

**Inferred why.**

- Inferred: `client.id` can stay optional and non-unique because, among the sources read, only logging (C1.1) and quotas (C1.5) use it. The principal is the identity that security relies on.

**Constraints behind the choice.** A broker cluster with a transaction coordinator that hands out PIDs and keeps the `transactional.id` → PID map in the transaction log (KIP-98 data flow). A producer holds a long-lived session with brokers. Exactly-once processing for Kafka Streams motivated the design (KIP-98 "Motivation"). The failure model is a "zombie" instance that keeps running after it has been replaced.

**Costs and dissent.**

- The client-side static hash of `transactional.id` to PID was considered and rejected (C1.40, C1.20).
- The design document admits a gap:

  Source: https://docs.google.com/document/d/1Sc8qlnc3K1OlOmDhs8YHZrndyvnFzZs2IAmklJ4wWJE/export?format=txt (quoted as C1.21)

  > this design protocol does not prevent a malicious producer client from “hijacking” another producer’s PID and hence its transactions (since the PID itself is a random 64-bit, in practice it should be very rare)

- KIP-447 (page metadata "Created by Jason Gustafson", C1.34) records the cost of a static `transactional.id`:

  Source: https://cwiki.apache.org/confluence/pages/viewpage.action?pageId=103093950 (read 2026-12-04) (quoted as C1.30)

  > For transactional producers, assignments are assumed to be static. Every transactional id must map to a consistent set of input partitions. To preserve the static partition mapping in a consumer group where assignments are frequently changing, the simplest solution is to create a separate producer for every input partition. This is what Kafka Streams does today. This architecture does not scale well as the number of input partitions increases.

**A producer that does not identify itself.** A plain Kafka producer with neither `client.id` nor `transactional.id` states no application identity. It gets `producer-<n>` from a process-local counter (C1.3, C1.4) and, with idempotence on as by default, a fresh PID at each start (C1.8, C1.13, C1.52); with idempotence turned off, no PID (C1.53; Inferred).

**Areas this comparable does not speak to.**

- A deployment environment field.
- A field naming the producing application's version. Whether the client library's name and version reach the broker was not checked (Unverified).
- Tying a session id to a producer for a downstream reader: the PID is not exposed to users (C1.7).

### C2. Snowplow (tracker protocol and Iglu; docs at `snowplow/documentation@73245036`)

**What it does.**

- **What a producer states: application id, platform and tracker version are "Yes" in the protocol's "Reqd?" column, and tracker namespace is "No".** Two layers differ, and they are reported separately. The protocol table:

  Source: https://raw.githubusercontent.com/snowplow/documentation/73245036c673f28d12883b399abf8899ad334a79/docs/fundamentals/canonical-event/index.md (read 2026-12-04) (quoted as C2.3, C2.19, C2.4, C2.6, C2.7)

  > | `aid`            | `app_id`       | `string`, max length 255 | Application ID           | Yes   |

  > | `p`              | `platform`     | `string`, max length 255 | Platform the app runs on | Yes   |

  > | `tna`            | `name_tracker` | `string`, max length 128 | Tracker namespace        | No    |

  > | `tv`             | `v_tracker`   | `string`, max length 100 | Tracker version          | Yes   |

  "Yes" in that column does not show that the pipeline rejects an event without the field. The same table marks `eid` "Yes", yet the page says enrichment fills it in when it is missing:

  > The `event_id` is the unique identifier (UUID) for the table row. This should be generated by trackers, but if missing will be generated by the enrichment process.

  Whether an event without `aid` is rejected is Unverified. At the tracker layer, the Java tracker *requires* both `appId` and the tracker namespace in its constructor (C2.8 below) and defaults the platform:

  Source: https://raw.githubusercontent.com/snowplow/documentation/73245036c673f28d12883b399abf8899ad334a79/docs/sources/java-tracker/installation-and-set-up/index.md (read 2026-12-04) (quoted as C2.9)

  > This is set by default to `srv` - "server-side app".

- **Where identity is stated.** At tracker initialisation, stamped on every event (C2.8). The application supplies it.

- **Uniqueness.** The app-information page describes `app_id` as unique:

  Source: https://raw.githubusercontent.com/snowplow/documentation/73245036c673f28d12883b399abf8899ad334a79/docs/events/ootb-data/app-information/index.md (quoted as C2.16)

  > | `app_id`           | text | Unique identifier for website / application

  No source read assigns or checks it. Inferred: uniqueness is left to the operator. Per event, `eid` is a UUID the tracker generates (C2.7). The web visit id `sid` is a UUID the tracker generates:

  Source: https://raw.githubusercontent.com/snowplow/documentation/73245036c673f28d12883b399abf8899ad334a79/docs/fundamentals/canonical-event/index.md (quoted as C2.17, C2.5)

  > Unique identifier (UUID) for this visit of this `domain_userid` to this domain

- **A component inside an application: the tracker namespace.**

  > The tracker namespace parameter is used to distinguish between different trackers. The name can be any string that doesn't contain a colon or semicolon character. Tracker namespacing allows you to run multiple trackers, pinging to different collectors.

- **Names that stay distinct downstream: a schema vendor in each custom event's schema URI, and in the warehouse column or table name.** Custom events and entities point to a schema `iglu:vendor/name/format/version`:

  Source: https://raw.githubusercontent.com/snowplow/documentation/73245036c673f28d12883b399abf8899ad334a79/docs/fundamentals/schemas/index.md (read 2026-12-04) (quoted as C2.10)

  > `vendor`: this usually refers to the company who has authored the schema. Most times this will be your company’s name. This could also be for organizing schemas from different groups in your organization if you have multiple teams working on different events and entities (e.g. `com.acme.android`, `com.acme.marketing`). Snowplow uses the reversed company internet domain for vendor names (e.g. `com.snowplowanalytics`).

  Source: https://raw.githubusercontent.com/snowplow/documentation/73245036c673f28d12883b399abf8899ad334a79/docs/api-reference/loaders-storage-targets/schemas-in-warehouse/index.md (read 2026-12-04) (quoted as C2.11, C2.12)

  > Each type of self-describing event and each type of entity get their own dedicated columns in the `events` table. The name of such a column is composed of the schema vendor, schema name and major schema version

  > Each type of self-describing event and each type of entity get their own dedicated tables. The name of such a table is composed of the schema vendor, schema name and its major version

  On most loaders on that page every schema gets columns in one shared `events` table (C2.11); on Redshift each schema gets its own table instead (C2.12). In either layout the column or table is named by vendor, name and version, not by application, and `app_id` is not part of the name. Inferred from C2.11 and C2.12:
  - Two producers that define `viewed_product` under different vendors land in different columns or tables.
  - Two that use the same vendor, name and major version share one, on the loaders that name a column or table by major version. BigQuery Loader 1.x names a column by the full schema version instead, so there two producers share a column only at the same full version:

    Source: https://raw.githubusercontent.com/snowplow/documentation/73245036c673f28d12883b399abf8899ad334a79/docs/api-reference/loaders-storage-targets/schemas-in-warehouse/index.md (quoted as C2.27)

    > Each type of self-describing event and each type of entity get their own dedicated columns in the `events` table. The name of such a column is composed of the schema vendor, schema name and full schema version

  What happens when they define it differently was found on that page for Redshift only, and there for one schema evolving, under "Versioning", not for two producers; applying it to two producers is Inferred. There a breaking change within one major version does not share the table, so the sharing inferred above holds there only for compatible definitions: from RDB Loader 6.0.0 the loader creates a separate table, named with the offending schema's version and a hash code of the schema, and older versions halt:

  Source: https://raw.githubusercontent.com/snowplow/documentation/73245036c673f28d12883b399abf8899ad334a79/docs/api-reference/loaders-storage-targets/schemas-in-warehouse/index.md (read 2026-12-04) (quoted as C2.28, C2.29, C2.30)

  > In this case, _upon receiving the first event with the offending schema_, the loader will instead create a new table, with a name like `com_example_button_press_1_0_1_recovered_9999999`, where:

  > * `9999999` is a hash code unique to the schema (i.e. it will change if the schema is overwritten with a different one)

  > Note that this behavior was introduced in RDB Loader 6.0.0. In older versions, breaking changes will halt the loading process.

  The hash is in a name the loader gives the table; nothing on the page has a producer state it. For BigQuery Loader 2.x and for Databricks the page's note on breaking changes is an included component, `<ParquetRecoveryColumns/>`, whose text was not read, and what happens on those two is Unverified. For Snowflake the page says the data is stored as is, in `VARIANT` form.

**Stated why.**

- *`app_id`, platform and tracker namespace* (Snowplow's own documentation; Snowplow Analytics authors the project):

  Source: https://raw.githubusercontent.com/snowplow/documentation/73245036c673f28d12883b399abf8899ad334a79/docs/fundamentals/canonical-event/index.md (quoted as C2.1, C2.2)

  > Use the application ID to distinguish events tracked from different applications or websites by the same Snowplow stack.

  > The platform ID is used to distinguish the same app running on different platforms, e.g. `iOS` vs `web`.

  Source: https://raw.githubusercontent.com/snowplow/documentation/73245036c673f28d12883b399abf8899ad334a79/docs/sources/java-tracker/installation-and-set-up/index.md (quoted as C2.8)

  > Both `trackerNamespace` and `appId` are required arguments when creating a `Tracker`. Snowplow events are designed to be stored in a single data warehouse/lake, regardless of their source, to make data modeling easier and provide a single valuable source of truth for your business. The tracker namespace allows you to distinguish events sent by this specific `Tracker`, if you are using multiple `Tracker` instances within your app. It's also the identifier for `Tracker` objects in the `Snowplow` class. The `appId` allows you to identify events from this specific application, if you are tracking from multiple places.

- *Self-describing schemas with a vendor.* From the 2014 design post, whose byline names its draft authors:

  Source: https://snowplow.io/blog/introducing-self-describing-jsons (read 2026-12-04; unpinned) (quoted as C2.14, C2.15, C2.13, C2.18)

  > Initial self-describing JSON draft. Date: 14 May 2014. Draft authors: Alexander Dean, Frederick Blundun.

  > Combined, these knowledge gaps leave us in a tight spot: when we come back to a folder full of our JSONs, how will we know how to validate them?

  > vendor tells us who created this JSON Schema

  The post's only use of "collisions" is about wrapping the payload in a `data` field, not about the vendor:

  > We have moved the JSON’s original property inside a data field. This sandboxing will prevent any accidental collisions should the JSON already have a schema field

  **No stated rationale found** for the vendor as a guard against two parties' event names colliding. Looked in: the 2014 post, `fundamentals/schemas`, `schemas-in-warehouse`.

**Inferred why.** Inferred: the vendor in the column or table name (C2.11, C2.12) keeps two vendors' same-named schemas apart in the warehouse as a side effect, whether or not that was the aim.

**Constraints behind the choice.** Many trackers on many platforms feed one collector and one warehouse, and events land in one shared warehouse: in one `events` table, or on Redshift in a table per schema (C2.8, C2.11, C2.12). Trackers are client libraries that send over HTTP (`docs/events/http-requests/index.md`). The pipeline validates each event against its schema, held in an Iglu repository, and sends the events that fail elsewhere:

Source: https://raw.githubusercontent.com/snowplow/documentation/73245036c673f28d12883b399abf8899ad334a79/docs/fundamentals/schemas/index.md (quoted as C2.20, C2.21)

> When data is [processed through your Snowplow pipeline](/docs/fundamentals/index.md), each event is validated against its schema and only valid events are allowed to pass through. [Failed events](/docs/fundamentals/failed-events/index.md) are sent to a separate location.

> We use it to store all the schemas associated with events and entities. It's called a schema repository or schema registry.

Each pipeline application that validates embeds a resolver, which looks a schema up in the registries its configuration lists, in priority order, until one returns it. A vendor prefix changes only the order. The page's example lists Iglu Central, for Snowplow-authored schemas, beside the operator's own Iglu Server:

Source: https://raw.githubusercontent.com/snowplow/documentation/73245036c673f28d12883b399abf8899ad334a79/docs/api-reference/iglu/iglu-resolver/index.md (read 2026-12-04) (quoted as C2.22, C2.23, C2.24)

> Iglu Resolver is a component embedded into many Snowplow applications, including Enrich and loaders. It's responsible for fetching schemas from Iglu registries and validating data against these schemas.

> When the resolver is asked for a schema, it checks its cache first. On a miss, it queries the configured registries in priority order until a registry returns the schema.

> `vendorPrefixes` — the resolver checks registries with a matching `vendorPrefix` first. Other registries aren't skipped, just queried later.

The page is written for self-hosted pipelines, through a callout it imports:

Source: https://raw.githubusercontent.com/snowplow/documentation/73245036c673f28d12883b399abf8899ad334a79/docs/reusable/iglu-self-hosted-only/_callout.md (read 2026-12-04) (quoted as C2.25, C2.26)

> If you're a Snowplow CDI customer, you don't need to manage Iglu directly — it's included in your pipeline.

> This page is for Self-Hosted customers.

Inferred: in a self-hosted pipeline, the operator decides through each application's resolver configuration which registries a schema's vendor, name and version are resolved against, and those registries need not all be the operator's. Priority sets the order of lookup; it does not make one schema key mean the same schema in every registry or pipeline. Producers do not coordinate. What happens when two listed registries hold different schemas under one key was not examined (see "Candidates not examined, or dropped"). Guarantees beyond validation, and the history behind Iglu, were not examined.

**Costs and dissent.** None found. Looked in: the canonical-event, schemas, warehouse and Java-tracker pages, and the 2014 post.

**Areas this comparable does not speak to.** An instance id for the producing process. A deployment environment field: none among the fields read. A tenant key: none in the pages read. A per-process run id: `sid` is a user's visit on the web, not a process run.

### C3. Segment (`analytics-python` 2.4.0) and RudderStack (`rudder-server` v1.94.3)

Kept brief: little stated reasoning was found. Segment's docs returned 403 and were not read, so Segment's documented intent is not reported.

**What it does.**

- **The source is resolved from a credential, or from a source-id header the server checks.** It is not a free-text field. Segment's library refuses to start without a `write_key`:

  Source: https://raw.githubusercontent.com/segmentio/analytics-python/2.4.0/segment/analytics/client.py (read 2026-12-04) (quoted as C3.1)

  > require("write_key", write_key, str)

  RudderStack's gateway maps the write key to a configured source, which carries a source id and a workspace id:

  Source: https://raw.githubusercontent.com/rudderlabs/rudder-server/v1.94.3/gateway/handle_http_auth.go (read 2026-12-04) (quoted as C3.4, C3.5)

  > // If the writeKey is valid and the source is enabled, the source auth info is added to the request context.

  > if s, ok := gw.writeKeysSourceMap[writeKey]; ok {

  Source: https://raw.githubusercontent.com/rudderlabs/rudder-server/v1.94.3/gateway/handle_http_auth.go (quoted as C3.6, C3.15)

  > SourceID:       s.ID,
  > WriteKey:       s.WriteKey,
  > WorkspaceID:    s.WorkspaceID,

  The same file has a second route, where the caller names the source in a header and the server rejects an unknown or disabled id:

  > // sourceIDAuth middleware to authenticate sourceID in the X-Rudder-Source-Id header.

  The code calls this authenticating. What the function checks is that the header names a configured source and that the source is enabled:

  Source: https://raw.githubusercontent.com/rudderlabs/rudder-server/v1.94.3/gateway/handle_http_auth.go (quoted as C3.23)

  > // If the sourceID is valid and the source is enabled, the source auth info is added to the request context.

  Inferred from C3.23: nothing in the function ties the caller to the source it names, so a caller that can reach these routes and knows a source id can name that source. What else guards the `/internal` routes, such as the network they are served on, was not examined.

  At the pin, the public event endpoints, such as `/v1/track`, use the write-key route. The source-id route serves the reverse-ETL and replay endpoints, which are registered under `/internal` only when internal endpoints are enabled. Other internal endpoints were not all checked.

  Source: https://raw.githubusercontent.com/rudderlabs/rudder-server/v1.94.3/gateway/handle_http.go (read 2026-12-04) (quoted as C3.16)

  > return gw.callType("track", gw.writeKeyAuth(gw.webHandler()))

  Source: https://raw.githubusercontent.com/rudderlabs/rudder-server/v1.94.3/gateway/handle_http_retl.go (read 2026-12-04) (quoted as C3.17)

  > return gw.callType("retl", gw.sourceDestIDAuth(gw.webHandler()))

  Source: https://raw.githubusercontent.com/rudderlabs/rudder-server/v1.94.3/gateway/handle_http_replay.go (read 2026-12-04) (quoted as C3.18)

  > return gw.callType("replay", gw.replaySourceIDAuth(gw.webHandler()))

  Source: https://raw.githubusercontent.com/rudderlabs/rudder-server/v1.94.3/gateway/handle_http_auth.go (quoted as C3.19)

  > return gw.sourceIDAuth(gw.authDestIDForSource(delegate))

  Source: https://raw.githubusercontent.com/rudderlabs/rudder-server/v1.94.3/gateway/handle_lifecycle.go (read 2026-12-04) (quoted as C3.20, C3.21, C3.22)

  > if gw.conf.internalEndpointsEnabled {
  > srvMux.Route("/internal", func(r chi.Router) {

  > r.Post("/retl", gw.webRetlHandler())

  > r.Post("/replay", gw.webReplayHandler())

  On both routes the server resolves the source and its workspace from its own configuration. Inferred: the workspace plays the part of a tenant-like key, so identity and that key are resolved together, from one credential or id. That Segment's server does the same is Unverified.

- **A run id beside the resolved source.** In each middleware in `handle_http_auth.go` that resolves a source, from a write key, from the write key of a webhook source, or from a source id, the gateway then copies a job-run id and a task-run id from request headers into the same request context. Each request's job carries the job-run id beside the source id:

  Source: https://raw.githubusercontent.com/rudderlabs/rudder-server/v1.94.3/gateway/handle_http_auth.go (quoted as C3.24, C3.25)

  > // augmentAuthRequestContext adds source job run id and task run id from the request to the authentication context.

  > arctx.SourceJobRunID = r.Header.Get("X-Rudder-Job-Run-Id")

  Source: https://raw.githubusercontent.com/rudderlabs/rudder-server/v1.94.3/gateway/handle.go (read 2026-12-04) (quoted as C3.26, C3.27)

  > "source_id":          sourceID,
  > "source_job_run_id":  sourcesJobRunID,

  > gw.logger.Warnn("event stream source found for event with sourceJobRunID",

  The header is not the only place. While it reads a request's events, the gateway replaces the header's job-run id with a non-empty one found in the first event's `context.sources`, and does the same for the task-run id (same function, not quoted):

  Source: https://raw.githubusercontent.com/rudderlabs/rudder-server/v1.94.3/gateway/handle.go (quoted as C3.28, C3.29)

  > if idx == 0 {
  > if v, _ := misc.MapLookup(eventContext, "sources", "job_run_id").(string); v != "" {

  > sourcesJobRunID = v

  Inferred from C3.24 to C3.29: the caller supplies the run ids, in a header or in the first event of a request, and the server records them beside the source it resolved. The warning quoted as C3.27 is on another path: it is in `extractJobsFromInternalBatchPayload`, which reads batches on the gateway's internal path, logs a job-run id that arrives for an event-stream source, and still records it in the job's parameters. What it suggests about which sources send a job-run id holds for that path only. The dedup key joins a job-run id to `messageId` (C3.7). Who generates a job-run id, what a run is, how long it lasts and what is guaranteed about it were not examined.

- **What the library states about itself, automatically.** Segment's library stamps its own name and version on every message, and generates a `messageId` (UUID4) when the caller gives none:

  Source: https://raw.githubusercontent.com/segmentio/analytics-python/2.4.0/segment/analytics/client.py (quoted as C3.3, C3.2)

  > msg["context"]["library"] = {"name": "analytics-python", "version": VERSION}

  > message_id = msg.get("messageId")
  > if message_id is None:
  >     message_id = uuid4()

  RudderStack's spec page lists the same fields and marks `channel` and `context` "Required":

  Source: https://www.rudderstack.com/docs/event-spec/standard-events/common-fields/ (read 2026-12-04; unpinned) (quoted as C3.12, C3.14, C3.10, C3.13, C3.11)

  > channel Required String Identifies the source of the event. Permitted values are mobile, web, server and sources.

  > context Required Object Contains all additional user information. The RudderStack SDKs populate this information automatically.

  > library Object Details about the RudderStack SDK you are using, like name and version.

  > app Object Gives detailed information related to your app, like build, name, namespace and version.

  > messageId String Unique identification for the event.

- **RudderStack deduplicates on `messageId`, and this is off by default.** When enabled, the key is `messageId` plus the source job run id:

  Source: https://raw.githubusercontent.com/rudderlabs/rudder-server/v1.94.3/processor/processor.go (read 2026-12-04) (quoted as C3.7, C3.8)

  > Key:   messageId + eventParams.SourceJobRunId,

  > proc.config.enableDedup = proc.conf.GetBoolVar(false, "Dedup.enableDedup")

  Source: https://raw.githubusercontent.com/rudderlabs/rudder-server/v1.94.3/config/config.yaml (quoted as C3.9)

  > Dedup:
  >   enableDedup: false
  >   dedupWindow: 3600s

  `services/dedup/dedup.go` checks the key string against one store and adds no scope of its own. Inferred: the key carries no source id. Whether one dedup store serves several sources, so that two sources' equal `messageId`s would collide, depends on deployment and is Unverified.

**Stated why.** None fetched. The lead's "`messageId` for dedup" is **Unverified** for Segment. For RudderStack, only the code shows `messageId` in a dedup key, and that dedup is off by default. Looked in: Segment's library source, RudderStack's common-fields page, and `rudder-server`'s gateway, processor, dedup service and config.

**Inferred why.** Inferred: resolving the source from a credential or a checked id means a producer cannot claim another source's identity without its key or, on the `/internal` routes, its id, and need not state a name beside the key or id. The id is checked for existence and status, not as a credential (C3.23).

**Constraints behind the choice.** Inferred from the gateway code: a source must already exist in the server's configuration (`writeKeysSourceMap`) before its data is accepted (C3.5). Where that configuration comes from was not checked. Deployment model, guarantees, failure model and history were not examined: Segment's documentation returned HTTP 403, and only RudderStack's code and one specification page were read.

**Costs and dissent.** None found.

**Areas this comparable does not speak to.** An instance id. A component inside an application: `context.library` names the SDK, not a module of the application. Event-name collisions across sources were not examined. A job-run id is tied to the resolved source (C3.24 to C3.27), but its lifetime and guarantees were not examined.

### C4. OpenLineage 1.55.0

**What it does.**

- **What a producer states: `producer` is required on every event, and `_producer` on every facet.** Both are URIs naming the code that produced the metadata:

  Source: https://raw.githubusercontent.com/OpenLineage/OpenLineage/1.55.0/spec/OpenLineage.json (read 2026-12-04) (quoted as C4.4, C4.32, C4.5)

  > "required": ["eventTime", "producer", "schemaURL"]

  > "required": ["_producer", "_schemaURL"]

  > URI identifying the producer of this metadata. For example this could be a git url with a given tag or sha

  Source: https://raw.githubusercontent.com/OpenLineage/OpenLineage/1.55.0/website/docs/spec/producers.md (read 2026-12-04) (quoted as C4.6)

  > The `_producer` value is included in an OpenLineage request as a way to know how the metadata was generated. It is a URI that links to a source code SHA or the location where a package can be found.

  Inferred from C4.5, C4.6 and the docs' examples (the dbt integration and the Python client): `producer` names the integration or library and its version, not the application. The job names what ran.

- **The job is named by `namespace` and `name`, both required in the schema's `Job.required`. The namespace comes from configuration or from a parent.**

  Source: https://raw.githubusercontent.com/OpenLineage/OpenLineage/1.55.0/website/docs/spec/naming.md (read 2026-12-04) (quoted as C4.7)

  > The `Job` identifier is composed of a `Namespace` and `Name`. The job namespace is usually set in OpenLineage client config. The job name is unique within its namespace.

  Source: https://raw.githubusercontent.com/OpenLineage/OpenLineage/1.55.0/spec/OpenLineage.md (read 2026-12-04) (quoted as C4.8)

  > [identified by a unique name within a namespace](Naming.md#Jobs) (which is assigned to the scheduler starting the jobs).

  Source: https://raw.githubusercontent.com/OpenLineage/OpenLineage/e1f41b28b2fad3565463299899cbc33ca9d598e5/spec/Naming.md (the last full version before it was marked obsolete; read 2026-12-04) (quoted as C4.14)

  > If there's a parent job, we use the same namespace, otherwise it is provided by configuration.

  No default job namespace was found in the sources read. That a job name is unique within its namespace is stated, but no source read shows it enforced.

  Outside the specification, the 2023 project blog post cited under "Stated why" shows the Marquez backend's API listing a namespace named `default`, described as:

  Source: https://openlineage.io/blog/whats-in-a-namespace/ (read 2026-12-04; unpinned) (quoted as C4.46)

  > The default global namespace for dataset, job, and run metadata not belonging to a user-specified namespace.

- **Runs: the client generates the id. It "must" be a UUID, and UUIDv7 "is recommended".**

  Source: https://raw.githubusercontent.com/OpenLineage/OpenLineage/1.55.0/spec/OpenLineage.md (quoted as C4.1)

  > A run is identified by a globally unique ID relative to its job definition. A run ID **must** be a [UUID](https://datatracker.ietf.org/doc/html/rfc4122).

  Source: https://raw.githubusercontent.com/OpenLineage/OpenLineage/1.55.0/website/docs/spec/object-model.md (quoted as C4.2)

  > Each run will have a uniquely identifiable `runId` that is generated by the client as [UUID](https://en.wikipedia.org/wiki/Universally_unique_identifier). The client is responsible for maintaining the `runId` between different Run State Updates in the same Run. It is recommended to use [UUIDv7](https://datatracker.ietf.org/doc/draft-ietf-uuidrev-rfc4122bis/) format.

  Source: https://raw.githubusercontent.com/OpenLineage/OpenLineage/1.55.0/website/docs/spec/naming.md (quoted as C4.26)

  > Runs are named using client-generated UUIDs. The OpenLineage client is responsible for generating them and maintaining them throughout the duration of the runcycle.

  The Python client says its UUID version is not to be relied on:

  Source: https://raw.githubusercontent.com/OpenLineage/OpenLineage/1.55.0/client/python/src/openlineage/client/uuid.py (quoted as C4.3)

  > UUID version is an implementation detail, and **should not** be relied on.

- **Tying a run to a producer.** Every run event carries both `run.runId` and `job` (the schema's `RunEvent.required` is `["run", "job"]`), so a consumer never has to work out the job from the run id. The `parent` run facet ties a child run to the job and run that spawned it:

  Source: https://raw.githubusercontent.com/OpenLineage/OpenLineage/1.55.0/spec/facets/ParentRunFacet.json (quoted as C4.15)

  > the id of the parent run and job, iff this run was spawn from an other run (for example, the Dag run scheduling its tasks)

  The schema describes the run id only as:

  Source: https://raw.githubusercontent.com/OpenLineage/OpenLineage/1.55.0/spec/OpenLineage.json (quoted as C4.25)

  > The globally unique ID of the run associated with the job.

  Inferred: the run id alone tells a consumer nothing about the job.

- **A component inside an application.** Facets can carry the engine and adapter version, and an integration type:

  Source: https://raw.githubusercontent.com/OpenLineage/OpenLineage/1.55.0/spec/facets/ProcessingEngineRunFacet.json and `.../spec/facets/JobTypeJobFacet.json` (read 2026-12-04) (quoted as C4.23)

  > OpenLineage adapter package version. Might be e.g. OpenLineage Airflow integration package version

  Source: https://raw.githubusercontent.com/OpenLineage/OpenLineage/1.55.0/spec/facets/JobTypeJobFacet.json (quoted as C4.24)

  > OpenLineage integration type of this job: for example SPARK|DBT|AIRFLOW|FLINK

  The parts of one application are separate jobs, named by templates and linked to a parent run (C4.14):

  Source: https://raw.githubusercontent.com/OpenLineage/OpenLineage/1.55.0/website/docs/spec/naming.md (quoted as C4.33, C4.34)

  > | Airflow task | `{dag_id}.{task_id}`          |

  > | Spark job    | `{appName}.{command}.{table}` |

- **Names that stay distinct downstream.** Dataset names are derived from physical location, so independent producers converge on them:

  Source: https://raw.githubusercontent.com/OpenLineage/OpenLineage/1.55.0/website/docs/spec/object-model.md (quoted as C4.11)

  > It has a unique name within a namespace derived from its physical location (i.e., db.host.database.schema.table). The combined namespace and name for a Dataset should be enough to uniquely identify it within a data ecosystem.

  Custom facet names "must" carry a project prefix:

  Source: https://raw.githubusercontent.com/OpenLineage/OpenLineage/1.55.0/spec/OpenLineage.md (quoted as C4.17, C4.16)

  > Custom facets must use a distinct prefix named after the project defining them to avoid collision with standard facets defined in the [OpenLineage.json](OpenLineage.json) spec.

  When two facets have the same name for the same entity, the later replaces the earlier entirely:

  > A facet is an atomic piece of metadata identified by its name. This means that emitting a new facet with the same name for the same entity replaces the previous facet instance for that entity entirely.

  Inferred: two producers that describe one dataset's schema differently overwrite each other's `schema` facet. What a consumer such as Marquez does was not checked.

  A registry proposal lets a producer claim a name. That name then becomes its custom-facet prefix and shortens its producer URI, and CI is to check prefixes against registered names:

  Source: https://raw.githubusercontent.com/OpenLineage/OpenLineage/1.55.0/proposals/2161/registry.md (read 2026-12-04; added by PR #2228, opened and merged by `julienledem`, `author_association` MEMBER, merged 2024-05-24, saved as `ol-pr-2228.json`) (quoted as C4.29, C4.30)

  > Each consumer or producer entity can claim a name, defined in the registry: “{name}”

  > Validate custom facet prefixes match the registered name

  A `spec/registry/` folder (`core`, `gcp`, …) exists at 1.55.0. Only the folder listing was seen; its contents were not read.

**Stated why.**

- *Naming conventions.* The current text:

  Source: https://raw.githubusercontent.com/OpenLineage/OpenLineage/1.55.0/website/docs/spec/naming.md (quoted as C4.9)

  > Employing a unique naming strategy per resource ensures that the spec is followed uniformly regardless of metadata producer.

  The clause "so we can connect lineage from various sources" survives only in the old `spec/Naming.md` and in the 2023 blog post. `Naming.md` was marked obsolete by commit `f9c727a0a507f1417b9bf4090c61fc56952360bb` (message "deprecate naming spec (#3495)", author login `harels`; saved as `ol-commit-f9c727a0a5.json`):

  Source: https://raw.githubusercontent.com/OpenLineage/OpenLineage/e1f41b28b2fad3565463299899cbc33ca9d598e5/spec/Naming.md (quoted as C4.10)

  > We define the unique name strategy per resource to ensure it is followed uniformly independently of who is producing metadata, so we can connect lineage from various sources.

  Source: https://raw.githubusercontent.com/OpenLineage/OpenLineage/1.55.0/spec/Naming.md (quoted as C4.22)

  > # This document is obsolete, please look at the [OpenLineage Naming Conventions](https://openlineage.io/docs/spec/naming)

- *Jobs tied to a schedule, not to code* (old `Naming.md`):

  Source: https://raw.githubusercontent.com/OpenLineage/OpenLineage/e1f41b28b2fad3565463299899cbc33ca9d598e5/spec/Naming.md (quoted as C4.12, C4.13)

  > Since what we care about is identifying the job as rooted in a recurring schedule, we want to capture that connection and make sure that we treat the same application logic triggered at different schedules as different jobs.

  > If the same code artifact (for example a Spark jar or a templated SQL query) is used in the context of different schedules with different input or outputs, then they are different jobs.

- *Namespaces.* From a project blog post, not the specification. Its byline reads "January 13, 2023 · 12 min read Michael Robinson OpenLineage Community Manager" (C4.20):

  Source: https://openlineage.io/blog/whats-in-a-namespace/ (read 2026-12-04; unpinned) (quoted as C4.18, C4.19)

  > The function of namespaces is to provide unique IDs for everything in the lineage graph so that jobs and datasets can be rendered as nodes.

  > If everything lived in a single namespace, every lineage graph would show everything that happened in an ecosystem – and be too cluttered to be useful.

- *`producer`*: "a way to know how the metadata was generated" (C4.6).
- *The registry* (proposal, MEMBER author per C4.29's source note):

  Source: https://raw.githubusercontent.com/OpenLineage/OpenLineage/1.55.0/proposals/2161/registry.md (quoted as C4.35, C4.31)

  > Allow third parties to register their implementations or custom extensions to make them easy to discover.

  > Producers can create and evolve their custom facets without requiring approval from the OpenLineage project.

- *UUIDv7 recommended*: **No stated rationale found** in `object-model.md` or `naming.md` themselves. The Python client's docstring says only that, with v7, "so for increasing instant values, returned UUID is always greater than previous one." (C4.27). The reason is in the change history. The sentence quoted as C4.2 was added by pull request #339 to the `OpenLineage/docs` repository, whose content was later copied into the main repository. It was opened by `dolfinus` (CONTRIBUTOR as fetched) and approved and merged by `pawel-big-lebowski` (COLLABORATOR) on 2024-06-27, and it points to an issue for its motivation:

  Source: https://github.com/OpenLineage/docs/pull/339 (read 2026-12-04) (quoted as C4.36)

  > Prefer using UUIDv7 over UUIDv4. Motivation is described here: https://github.com/OpenLineage/OpenLineage/issues/2541

  The issue, by the same contributor (2024-03-27), gives database indexes and partitioning as the reason, and proposes the recommendation for other implementations:

  Source: https://github.com/OpenLineage/OpenLineage/issues/2541 (read 2026-12-04) (quoted as C4.37, C4.38)

  > uuid4 values have only `random_part`, so values are randomly distributed. This messes up with database indexes (e.g. primary keys) because B-Tree indexes are designed for comparable values, but here random prefix is compared with another random prefix.

  > The proposal is to replace all occurrences of uuid4 with uuid7 in the source code, and also recommend to use new uuid version for third-party implementations of specification.

  The Python client's change (pull request #2687, same author, merged by `mobuchowski`, MEMBER, on 2024-05-15) states the expected benefit and a caveat; the Java change, #2686, carries the same text:

  Source: https://github.com/OpenLineage/OpenLineage/pull/2687 (read 2026-12-04) (quoted as C4.39, C4.40)

  > New UUID version produces monotonically increasing values, which leads to more performant queries on OL consumer side.

  > **Note**: UUID version is an implementation detail, and can be changed in future.

  The performance gain is an expected one. Its only support in the thread is the contributor's own benchmark, which the contributor qualifies:

  Source: https://github.com/OpenLineage/OpenLineage/issues/2541#issuecomment-2107062895 (quoted as C4.41)

  > Of course, this is just a benchmark, not a real load.

  The reason is a contributor's, and the project's reviewers merged the changes; in the comments and reviews of #2686 and #2687, no reviewer restated it.

**Inferred why.** Inferred: deriving dataset names from physical location lets producers that never coordinate at run time converge on one name without a registry, provided they follow the same convention and, where it allows two formats, the same format (C4.9, C4.21, C4.44).

**Constraints behind the choice.** Many heterogeneous integrations (Airflow, Spark, dbt, Flink) emit run events to one lineage backend. Producers do not coordinate at run time; they agree on a dataset's name only by following the same published naming convention, and the backend joins the graph by name. Where the convention allows two formats for one source, as for Snowflake, names in the two formats do not join (C4.21, C4.44). Run events are additive over a run's lifecycle (`spec/OpenLineage.md`, "Lifecycle"), and the specification requires a producer to send at least a start and a terminal event for each run (C4.45). Other guarantees, the failure model and history: not examined.

Source: https://raw.githubusercontent.com/OpenLineage/OpenLineage/1.55.0/website/docs/spec/naming.md (quoted as C4.44)

> Using the legacy Snowflake account locator format (that will create `snowflake://{locator}.{region}.{cloud}` dataset IDs) is supported,
> but it forces dataset IDs that won’t match IDs created with the orgname-account_name format.

Source: https://raw.githubusercontent.com/OpenLineage/OpenLineage/1.55.0/spec/OpenLineage.md (quoted as C4.45)

> Sending at least a START event and a
> COMPLETE/FAIL/ABORT event is required.

**Costs and dissent.** The naming page records the cost of location-derived names when one store has two identifier formats:

Source: https://raw.githubusercontent.com/OpenLineage/OpenLineage/1.55.0/website/docs/spec/naming.md (quoted as C4.21)

> If you switch formats later, existing lineage nodes won’t connect to new ones.

The blog (unpinned) notes that one Spark dataset written by Hive table name and read by path meant "this naming conflict could break the lineage graph" (C4.28), until `SymlinksDatasetFacet` was added.

On UUIDv7, a reviewer of the Java change (`pawel-big-lebowski`, COLLABORATOR) asked what monotonic ids add over the events' `eventTime`, and named as one cost a promise consumers might come to rely on. The author replied that documentation could say the version is not to be relied on; the pull requests' descriptions, written before the objection, already carried that caveat (C4.40):

Source: https://github.com/OpenLineage/OpenLineage/pull/2686#issuecomment-2106816316 (read 2026-12-04) (quoted as C4.42)

> we're adding unclear assumption on monotonically increasing ids that consumer can depend on and which can get broken in future.

`mobuchowski` (MEMBER) noted on the issue that one integration needed run ids it could compute again rather than store. Pull request #2687's description says it replaced those `uuid3()` calls too, with a UUIDv7 function that takes a time and data (not quoted):

Source: https://github.com/OpenLineage/OpenLineage/issues/2541#issuecomment-2059432536 (read 2026-12-04) (quoted as C4.43)

> We are also using uuid3 in Airflow integration, where we need to generate deterministic run ids, because we're not storing it between START/COMPLETE events

**Areas this comparable does not speak to.** A tenant: none in the specification read. A per-process instance id. A deployment environment field: none, though the old `Naming.md` examples put the environment into the namespace (`airflow-staging`, `airflow-prod`).

### C5. Grafana Mimir 3.2.7 and Loki 3.7.11 tenancy (with Cortex v1.22.0 docs)

**What it does.**

- **Identity beside a tenant: kept apart.** The tenant travels in the `X-Scope-OrgID` HTTP header. The producer's identity travels in labels on each series or stream, such as the HA tracker's `cluster` (below) or Loki's `service_name`.

  Source: https://raw.githubusercontent.com/grafana/mimir/mimir-3.2.7/docs/sources/mimir/manage/secure/authentication-and-authorization.md (read 2026-12-04) (quoted as C5.1, C5.2)

  > Grafana Mimir is a multi-tenant system where tenants can query metrics and alerts that include their tenant ID. The query takes the tenant ID from the `X-Scope-OrgID` parameter that exists in the HTTP header of each request

  > To protect Grafana Mimir from accidental or malicious calls, you must add a layer of protection such as a reverse proxy that authenticates requests and injects the appropriate tenant ID into the `X-Scope-OrgID` header.

  Source: https://raw.githubusercontent.com/grafana/loki/v3.7.11/docs/sources/operations/multi-tenancy.md (read 2026-12-04) (quoted as C5.10, C5.11, C5.12, C5.13)

  > Grafana Loki is a multi-tenant system; requests and data for tenant A are isolated from tenant B. Requests to the Loki API should include an HTTP header (`X-Scope-OrgID`) that identifies the tenant for the request.

  > When configured with `auth_enabled: false`, Loki uses a single tenant. The `X-Scope-OrgID` header is not required in Loki API requests. The single tenant ID will be the string `fake`.

  Multi-tenant mode is the default, a request without the header fails, and a push may name only one tenant:

  Source: https://raw.githubusercontent.com/grafana/loki/v3.7.11/docs/sources/operations/multi-tenancy.md (quoted as C5.25, C5.24, C5.23)

  > Loki defaults to running in multi-tenant mode.

  > When `auth_enabled: true`, a request that does not include the `X-Scope-OrgID` header fails with an HTTP `401 Unauthorized` error and the message `no org id`.

  > Calls to `GET /loki/api/v1/tail`, `POST /loki/api/v1/push`, and `POST /otlp/v1/logs` will return an HTTP 400 error if more than one tenant is defined in the HTTP header.

  The tenant is not stored as a label. A synthetic label is added only to results that span tenants:

  > The `__tenant_id__` label is not stored with the log data. Loki adds it to the results only when a query spans more than one tenant.

  > If the label `__tenant_id__` is already present in a log stream, it is prepended with the string `original_`.

- **A producer that does not identify itself: Loki fills in a default.** Without a `service_name` label, Loki takes the first non-empty label from a list. Failing all of them, it applies `unknown_service`:

  Source: https://raw.githubusercontent.com/grafana/loki/v3.7.11/docs/sources/get-started/labels/_index.md (read 2026-12-04) (quoted as C5.14, C5.15)

  > Loki automatically tries to populate a default `service_name` label while ingesting logs.

  > If no label is found matching the list, a value of `unknown_service` is applied.

- **Uniqueness and coordination: the HA tracker.** A redundant pair of Prometheus servers is identified by a cluster label, and each member by a replica label. Both are optional external labels that the operator sets. Without both, samples are not deduplicated. The replica label is dropped at ingest.

  Source: https://raw.githubusercontent.com/grafana/mimir/mimir-3.2.7/docs/sources/mimir/configure/configure-high-availability-deduplication.md (read 2026-12-04) (quoted as C5.3, C5.19, C5.4, C5.22, C5.5, C5.6, C5.20)

  > The HA tracker deduplicates incoming samples based on a cluster and replica label expected on each incoming series. The cluster label uniquely identifies the cluster of redundant Prometheus servers for a given tenant. The replica label uniquely identifies the replica within the Prometheus cluster.

  > Incoming samples are considered duplicated (and thus dropped) if they are received from any replica that is not the currently elected leader within a cluster.

  > If the HA tracker is enabled but incoming samples contain only one or none of the cluster and replica labels, these samples are accepted by default and never deduplicated.

  > Set the replica label so that the value for each Prometheus cluster is unique in that cluster.

  > Grafana Mimir drops this label when ingesting data, but preserves the cluster label. This way, your time series won't change when replicas change.

  > These two label names are configurable on a per-tenant basis within Grafana Mimir.

  > The HA tracker requires a key-value (KV) store to coordinate which replica is currently elected.

  The cluster name is scoped to a tenant (C5.3), and the operator chooses it. Cortex's guide shows a pod name as the replica value (C5.9):

  Source: https://raw.githubusercontent.com/cortexproject/cortex/v1.22.0/docs/guides/ha-pair-handling.md

  > __replica__: replica1 (or pod-name)

- **Names that stay distinct downstream.** Inferred from the pages read: within a tenant, series are told apart by their labels alone, and no producer namespace is put on a metric name. Across tenants, series with identical labels stay apart by tenant (C5.16).

**Stated why.**

- *HA deduplication*, Mimir docs:

  Source: https://raw.githubusercontent.com/grafana/mimir/mimir-3.2.7/docs/sources/mimir/configure/configure-high-availability-deduplication.md (quoted as C5.7)

  > Grafana Mimir already performs replication for redundancy, so you do not need to ingest the same data twice.

  The Cortex guide says the same for Cortex:

  Source: https://raw.githubusercontent.com/cortexproject/cortex/v1.22.0/docs/guides/ha-pair-handling.md (quoted as C5.8)

  > Cortex already does replication for redundancy, and it doesn't make sense to ingest the same data twice.

  *Dropping the replica label*: "This way, your time series won't change when replicas change." (C5.5).

- *A tenant label only on cross-tenant results.* This is Cortex's stated why, for Cortex. The accepted proposal's header reads:

  Source: https://raw.githubusercontent.com/cortexproject/cortex/v1.22.0/docs/proposals/cross-tenant-query-federation.md (quoted as C5.18)

  > - Author: [Christian Simon](https://github.com/simonswine)

  The role is taken only from that header. That the reason carries over to Mimir's and Loki's `__tenant_id__` behaviour is Inferred.

  Source: https://raw.githubusercontent.com/cortexproject/cortex/v1.22.0/docs/proposals/cross-tenant-query-federation.md (quoted as C5.16, C5.17)

  > The series in different tenants might have exactly the same labels and hence potentially collide which each other.

  > In order to be able to always identify the tenant correctly, queries using multiple tenants should inject a tenant label named `__tenant_id__` and its value containing the tenant ID into the results.

- *Why the tenant travels in a header rather than a label*: **No stated rationale found.** Looked in: Mimir `about-tenant-ids.md` and `authentication-and-authorization.md`, Loki `multi-tenancy.md`, and the Cortex HA guide and federation proposal.

**Inferred why.** Inferred: a header that an authenticating proxy injects (C5.2) lets the platform, not the producer, assert the tenant, and leaves the producer's labels unchanged.

**Constraints behind the choice.** Prometheus HA pairs scrape the same targets and push the same series. The store replicates internally and wants one copy (C5.7). A KV store elects the leader (C5.20). By default the leader fails over after 30 seconds without samples (Mimir HA page). Loki runs multi-tenant by default, refuses a request with no tenant, and refuses a push that names more than one (C5.23 to C5.25). History: why a Cortex proposal bears on Mimir and Loki was not established from a primary source. Mimir's README at the pin links a guide to migrating from Cortex, which suggests a shared lineage (Inferred).

**Costs and dissent.** Two costs, neither quoted in the TSV:

- The Mimir HA page notes that, by default, the tracker checks only the first series in a request, and offers experimental per-series dedup where that assumption fails (`mimir-ha-dedup.md`).
- Loki advises operators on tenant id length:

  Source: https://raw.githubusercontent.com/grafana/loki/v3.7.11/docs/sources/operations/multi-tenancy.md (quoted as C5.21)

  > Operators are recommended to use a reasonable limit for uniquely identifying tenants; 20 bytes is usually enough.

**Areas this comparable does not speak to.** A component inside an application. Run or session ids. A version field. Producer-defined schemas: labels have no schema.

## D. The run id's own format

### D1. UUIDv7, RFC 9562 (May 2024, Standards Track)

The specification makes a run's id a UUIDv7 (`entity Run`). No survey group was given RFC 9562; the author fetched it. Research 12, C2, covered UUIDv7 for a different question (recognising a repeat). This section asks only what the format says about identifying, and not identifying, whoever made the id. Read 2026-12-04.

**What it does.**

- **A UUIDv7 is a timestamp and random bits. Nothing in it names a host, a process or an application.** The 48 most significant bits are Unix time in milliseconds; the rest, apart from the version and variant bits, are random, or random with an optional counter or sub-millisecond fraction.

  Source: https://www.rfc-editor.org/rfc/rfc9562.txt (quoted as D1.1, D1.2)

  > UUIDv7 values are created by allocating a Unix timestamp in
  > milliseconds in the most significant 48 bits and filling the
  > remaining 74 bits, excluding the required version and variant bits,
  > with random bits for each new UUIDv7 generated to provide uniqueness
  > as per Section 6.9.

  > Implementations SHOULD utilize UUIDv7 instead of UUIDv1 and UUIDv6 if
  > possible.

- **Uniqueness comes from randomness, with no coordination.** Two further methods are described for many generators writing to one place: an embedded node id, whose creation and negotiation the RFC leaves out of scope, and a central registry, which it does not recommend. Neither is required.

  Source: https://www.rfc-editor.org/rfc/rfc9562.txt (quoted as D1.3, D1.4, D1.5, D1.6)

  > Some implementations MAY desire the utilization of multi-node,
  > clustered, applications that involve two or more nodes independently
  > generating UUIDs that will be stored in a common location.  While
  > UUIDs already feature sufficient entropy to ensure that the chances
  > of collision are low, as the total number of UUID generating nodes
  > increases, so does the likelihood of a collision.

  > Likewise, utilization
  > of either method is not required for implementing UUID generation in
  > distributed environments.

  > Furthermore, the creation and negotiation of unique node ids among
  > nodes is also out of scope for this specification.

  > As applications scale, the communication with the central registry
  > could become a bottleneck and impact UUID generation in a negative
  > way.  Shared knowledge schemes with central/global registries are
  > outside the scope of this specification and are NOT RECOMMENDED.

- **A reader is told to treat the value as opaque.**

  Source: https://www.rfc-editor.org/rfc/rfc9562.txt (quoted as D1.7)

  > As general guidance, avoiding parsing UUID values unnecessarily is
  > recommended; instead, treat UUIDs as opaquely as possible.

- **What the timestamp tells a reader.** The RFC says that, with an embedded counter, it signals order of creation, and that it defines nothing about the application; the counter is optional (section 5.7):

  Source: https://www.rfc-editor.org/rfc/rfc9562.txt (quoted as D1.8)

  > The timestamp in conjunction with an embedded counter does signal the
  > order of creation for a given UUID and its corresponding data but
  > does not define anything about the data itself or the application as
  > a whole.

**Stated why** (the RFC's own text; its authors are named on its title page).

- **No coordination:**

  Source: https://www.rfc-editor.org/rfc/rfc9562.txt (quoted as D1.9)

  > The fact that UUIDs can be used to create unique, reasonably
  > short values in distributed systems without requiring coordination
  > makes them a good alternative,

- **Why the host left the id.** Among its reasons for new versions, the RFC lists the MAC address that UUIDv1 put in its node field:

  Source: https://www.rfc-editor.org/rfc/rfc9562.txt (quoted as D1.10)

  > Privacy and network security issues arise from using a Media
  >        Access Control (MAC) address in the node field of UUIDv1.
  >        Exposed MAC addresses can be used as an attack surface to locate
  >        network interfaces and reveal various other information about
  >        such machines (minimally, the manufacturer and, potentially,
  >        other details).  Additionally, with the advent of virtual
  >        machines and containers, uniqueness of the MAC address is no
  >        longer guaranteed.

- **Opacity:** "Applications typically tend to be simpler, be more interoperable, and perform better when this advice is followed." (section 6.12).

**Inferred why.** Inferred: an id that names no host can be made anywhere, including in a container whose MAC address is not unique, without asking anyone.

**Constraints behind the choice.** Generators may be many and independent (section 6.4); a CSPRNG SHOULD be used and reseeded "upon state changes, such as process forks" (section 6.9). Failure model: the order a UUIDv7 gives depends on the clock, and the RFC asks an implementation to check for a value that is not greater than the last:

Source: https://www.rfc-editor.org/rfc/rfc9562.txt (quoted as D1.13)

> Implementations SHOULD check if the currently generated UUID is
> greater than the previously generated UUID.  If this is not the
> case, then any number of things could have occurred, such as clock
> rollbacks, leap second handling, and counter rollovers.

History: RFC 9562 obsoletes RFC 4122 (its title page).

**Costs and dissent.** The version that chose otherwise is UUIDv1, whose node field usually carries the generating host's IEEE 802 address. The RFC also allows a randomly derived node value, and describes a UUIDv1 that does not identify the host:

Source: https://www.rfc-editor.org/rfc/rfc9562.txt (quoted as D1.11, D1.12)

> The node field consists of an IEEE 802 MAC address, usually the host
> address or a randomly derived value per Sections 6.9 and 6.10.

> This section describes how to generate a UUIDv1 or UUIDv6 value if an
> IEEE 802 address is not available or its use is not desired.

The RFC keeps UUIDv1 for compatibility and gives the costs of a MAC address in its node field quoted under D1.10. Collisions are unlikely, not impossible, and grow with the number of generators (D1.3).

**Areas this comparable does not speak to.** What a producer states about itself, a component, names downstream, where identity is stated and a tenant-like key: a UUID is none of these. It bears only on uniqueness and coordination, and on what a consumer can tell from a run id alone.

## Across the seven areas

What the sections above show, area by area, as the ticket names the areas. This is a summary of what the comparables do and say. It does not say what fits this client; that comes later, under "Fit".

### What a producer states

- **A producer's name is required by some, filled in by default by others, and both in OpenTelemetry.** Required: OpenTelemetry's SDK MUST provide `service.name`, and falls back to `unknown_service:<executable>` (A1.1, A1.2); CloudEvents makes `source`, the context in which an event happened, REQUIRED (B3.5), though one source may span several producers (B3.7); Kafka Streams' `application.id` is required with no default (C1.25); the Pushgateway requires `job` in a group (A2.21); Snowplow's Java tracker requires an app id, and the protocol marks `aid` "Yes" in its "Reqd?" column (C2.8, C2.3). Filled in, and not stated as required of the producer: Loki fills in `service_name` from other labels, or `unknown_service` (C5.14, C5.15); Datadog defaults a log's service to the container's short image name when no Autodiscovery logs configuration is present (A3.7), and its Kubernetes instructions ask for its three environment variables only of applications that use APM, where in Kubernetes an `env` given to the Agent is still the default on APM spans, and for APM in containers Datadog can set `version` itself (A3.10 to A3.14); Beats copies `service.type` into `service.name` when no name is given (B2.49). Sentry requires neither release nor environment on an event (B4.3), and defaults the environment to `production` and guesses the release (B4.7, B4.24, B4.27).
- **Instance, version and environment are optional nearly everywhere.** OpenTelemetry makes `service.version` Recommended. `deployment.environment.name` identifies a `deployment` entity, but it does not change which service a Resource identifies (A1.9). ECS requires only `@timestamp` and `ecs.version` (B2.14, B2.15). Syslog lets each of HOSTNAME, APP-NAME, PROCID and MSGID be the NILVALUE (B1.24, B1.25). Sentry makes release and environment optional on events (B4.3), but requires the release on a session (B4.32).
- **The software that sends often names itself, apart from the application.** OpenTelemetry's `telemetry.sdk` group (A1.2), Sentry's `sdk` interface (B4.9), Segment's `context.library` (C3.3), OpenLineage's `producer` (C4.5, C4.6), Snowplow's tracker version (C2.6) and syslog's `origin` software (B1.19). OpenTelemetry's Resource describes "the source of the telemetry, rather than the component that technically produces it" (A1.17).
- **Some require nothing of the producer at all**: Prometheus scraping, statsd and a plain Kafka producer (see "Comparables that chose otherwise").

### Uniqueness and coordination

- **Uniqueness is mostly an obligation on whoever sets the value, and for these values nothing detects a breach.** OpenTelemetry's triplet "MUST be globally unique" (A1.3), CloudEvents' `source` + `id` (B3.1), Kafka Streams' `application.id` (C1.24, C1.26), Sentry's release names (B4.5) and Snowplow's `app_id` (C2.16). For these five, none of the sources read shows the system detecting a breach. Sentry's server does keep one release per organisation and name, but a second application that picks a name in use is joined to the existing release, not refused (B4.41, B4.42; Inferred). Where a check was found, the party that checks holds every claim in one place (Inferred): Prometheus refuses a configuration that repeats a `job_name` (A2.30), and Kafka fences a duplicate `transactional.id` (below, under "A duplicate claim"). OpenTelemetry calls two writers of one stream "an error state, or misbehaving system" that receivers SHOULD deduplicate (A1.34), and an open issue reports colliding identities in practice (A1.41 to A1.43). CloudEvents' working group put the MUST on the pair and kept a unique `source` per producer a MAY, over a dissent that a producer cannot police an application it does not run (B3.4, B3.23 to B3.25).
- **Generated ids need no coordination.** OpenTelemetry recommends a random UUID, or a UUIDv5 over a stable platform value (A1.4). Beats generates both of its agent ids (B2.39 to B2.41). OpenLineage's run id "must" be a UUID (C4.1). RFC 9562 relies on randomness, and calls a central registry "NOT RECOMMENDED" (D1.6).
- **Ids handed out by a broker or registry.** Kafka's broker assigns the producer id. Its design document answers two questions (C1.40). A user-provided `transactional.id` is kept for persistence across sessions and for authorisation (C1.15 to C1.18). A compact producer id goes in messages because "size is a premium" (C1.19). The stated reason for generating that id on the broker, rather than hashing the `transactional.id` on the client, is the risk of collision (C1.20). Syslog's enterprise numbers come from IANA (B1.35). OpenLineage has a proposal for a registry of producer names (C4.29, C4.30).
- **Names taken from the platform.** Prometheus's `instance` is the scraped address unless relabelling sets it (A2.2, A2.31). Syslog's HOSTNAME prefers an FQDN (B1.2). Datadog reads environment variables or orchestrator labels (A3.3). OpenTelemetry's platform detectors are separate packages (A1.15), and its convention treats pod name and namespace as confidential, to be hashed rather than exposed (A1.5, A1.58).
- **A duplicate claim.** Kafka fences the older instance holding a `transactional.id` (C1.11, C1.12). For a `group.instance.id` the outcome depends on the group protocol: under the classic protocol, the consumer's default at the pin, the newer member replaces the older and the older is fenced; where both use the `consumer` protocol, the newer is refused until the older leaves (C1.39, C1.47 to C1.51). The Pushgateway lets the last push replace the whole group, with `PUT`, or the metrics of the same names in it, with `POST` (A2.22, A2.23). Mimir's HA tracker drops all but the elected replica (C5.19). OpenTelemetry asks receivers to presume one writer was meant and remove the overlap, and leaves open which points to keep (A1.34, A1.81). Prometheus refuses to load a configuration that repeats a `job_name` (A2.30). Sentry links a second project to the existing release of the same name (B4.41, B4.42). Elsewhere, nothing in the sources read happens.
- **Ids that change at every restart.** Beats keeps one id per start beside a persisted one (B2.5, B2.10, B2.41). Kafka's producer id is new for every idempotent producer instance, the default, so idempotence holds within a session, and covers the producer's own retries, not the application's re-sends (C1.8, C1.52, C1.57, C1.58); at the 4.4.0 pin a running producer can also be given a new id when its epoch is exhausted, so a producer id need not map one to one onto a producer's run (C1.42, C1.43; Inferred). OpenTelemetry's random instance id changes at every restart (A1.52); its text once allowed that (A1.48) and now says nothing; its entities proposal values long-lived ids over ephemeral ones (A1.62); and its maintainers name the cost in crash loops (A1.54, A1.57) and in runtimes that start per request (A1.59 to A1.61). Syslog's PROCID changes at restart, and the RFC warns it may not (B1.9).

### A component inside an application

- **Belonging to a handle the component obtains, stated once per handle.** OpenTelemetry's instrumentation scope is given when a Meter, Tracer or Logger is obtained, and one producer may obtain many (A1.19 to A1.21). On the wire each scope is sent once per batch, beside its own data; exported to Prometheus, it becomes by default a label on every point (A1.40, A1.80). Its stated why is to attribute data to, and control, the library that produced it (A1.22 to A1.25). Snowplow's tracker namespace distinguishes several trackers in one application (C2.5, C2.8).
- **Belonging to each event.** ECS's `event.module` and `event.dataset` (B2.20, B2.21), Sentry's `logger` (B4.8), syslog's MSGID as a message type (B1.11).
- **In the name.** Prometheus's application prefix (A2.8) and labels inside a library (A2.15); statsd's dotted names (A4.2).
- **A separate identity of its own.** Sentry advises a project per component (B4.17, B4.18). OpenLineage makes each task its own job, tied to a parent run (C4.15, C4.33). OpenTelemetry's own definition makes a `service` one component of an application (A1.10).

### Names that stay distinct downstream

- **A producer attribute beside the name.** OpenTelemetry identifies a metric stream by Resource, scope and name (A1.31). Prometheus keeps names apart by the target labels its server attaches (A2.2, A2.7). Neither changes the name.
- **A prefix or namespace in the name.** Syslog's `name@<enterprise number>` (B1.14), CloudEvents' reverse-DNS `type` (B3.8), Snowplow's vendor in schema URIs and in warehouse column and table names (C2.10 to C2.12), OpenLineage's custom-facet prefix (C4.17), Prometheus's application prefix (A2.8), and Kafka Streams' prefix on its internal topics (C1.24).
- **A name derived so that producers converge.** OpenLineage derives dataset names from physical location so that independent producers agree on them (C4.9, C4.11), provided they follow the same naming convention and, where it allows two formats, the same one (C4.21, C4.44).
- **Where data is stored.** Elastic stores by `{type}-{dataset}-{namespace}`, where the dataset, not the producer, carries the structure (B2.17, B2.26, B2.28).
- **Nothing.** statsd aggregates a name from every producer into one bucket (A4.3).
- **Two producers defining one name differently.** The Pushgateway refuses a push that would give one name two types (A2.24), unless the operator turns that check off, when the inconsistency fails every scrape instead (A2.32). Syslog forbids a change to a defined name and asks for a new one (B1.16). CloudEvents says an incompatible change "should generally" change the `type` (B3.18). OpenLineage lets the later facet replace the earlier (C4.16). Confluent Schema Registry's default subject strategy derives the subject from the topic and checks the compatibility of schemas registered under it, not of each record: compatible versions of one record type are allowed, several record types in one topic "Not generally", and schema references are the documented way to combine event types (C1.32, C1.44 to C1.46). That check can be turned off, and a Confluent broker checks a record's schema id only on a topic that turns this on, which is off by default (C1.54 to C1.56). Research 15 covers what OpenTelemetry and Prometheus do, including OpenTelemetry's rule that a Prometheus exporter drop a whole metric rather than expose one name with two types (research 15, C5). That rule is still in `compatibility/prometheus_and_openmetrics.md` at v1.63.0, under "Metric Metadata", status Stable; the rest was not re-checked here.

### Where identity is stated, and who supplies it

- **Once, at start-up, by the application or its configuration.** OpenTelemetry's Resource, fixed when the provider is created (A1.16); Sentry's options at `init` (B4.29); Snowplow's tracker (C2.8); Kafka's client configuration (C1.1).
- **By the platform.** Prometheus's server (A2.11, A2.13); Datadog's Agent from environment variables or orchestrator labels (A3.3); OpenTelemetry's detectors (A1.14, A1.15, A1.18); Elastic's Fleet policy for a namespace (B2.31).
- **On every message.** Syslog (B1.4), CloudEvents (B3.1), ECS (B2.42).
- **By a credential.** RudderStack resolves the source from a write key on its public event endpoints (C3.5, C3.16), and Segment's library requires one (C3.1), though what Segment's server does with it is Unverified; Sentry's DSN selects the project (B4.15, B4.16); Mimir's tenant is injected by a proxy (C5.2).
- **The stated reasons divide.** Prometheus: "It’s not for an application to say where it fits in your label taxonomy" (A2.11). OpenTelemetry: jsuereth, arguing on semantic-conventions PR #312 that `service` and `service.instance.id` are the SDK's to supply, wrote that the SDK must give a baseline because "We *cannot* assume an OpenTelemetry collector in every OTEL deployment" (A1.56); the specification still does not require the instance id that comment argued for (A1.2), and in February 2026 no implementation set it by default (A1.51), though the Python SDK has since 1.43.0, and still did at 1.45.3 (A1.82, A1.84), and detection spares users configuring resource information by hand (A1.18). Datadog: setting `env` in the SDK keeps it "closer to the application that is generating the traces" (A3.5).

### Tying a run to a producer

- **Carried together.** OpenLineage puts the run and the job in every run event, and links a child run to its parent (C4.15, C4.25). Beats puts the ephemeral id beside the persisted id and the host (B2.42). Sentry fixes a session's release and environment in its attributes (B4.32 to B4.34). RudderStack's gateway records a job-run id from the request beside the source it resolved (C3.24 to C3.27).
- **Not exposed.** Kafka's producer id lives inside the protocol (C1.7).
- **What a consumer can tell from the id alone.** Not its producer, by the comparables' own design: OpenTelemetry treats the instance id as opaque (A1.5), RFC 9562 asks readers to treat a UUID as opaque (D1.7), CloudEvents keeps `id` to uniqueness checking (B3.14), and a UUIDv7 is a timestamp and random bits (D1.1). Its timestamp, "in conjunction with an embedded counter", signals order of creation but "does not define anything about the data itself or the application as a whole" (D1.8). The counter is optional (section 5.7), and the RFC makes no guarantee of how close the timestamp is to the actual time (section 6.1), so two ids made in one millisecond without a counter, or by generators whose clocks differ, need not sort in the order they were made (Inferred). OpenTelemetry's conventions name the cost of a bare id with everything else on a side channel: storage "needing to join data back together" (A1.73).

### Identity and a tenant-like key

- **Kept apart.** Mimir and Loki take the tenant from an `X-Scope-OrgID` header, apart from the labels that identify a producer, which need be unique only within a tenant (C5.1, C5.3, C5.10). Kafka keeps the broker-chosen principal apart from the client-chosen `client.id`, and pairs them for quotas (C1.5). Kafka calls the principal the clients' identity ("The identity of Kafka clients is the user principal", C1.5); reading it as a tenant-like key is Inferred. Elastic keeps `data_stream.namespace`, an "arbitrary grouping", in fields apart from `service.*` (B2.19, B2.30). ECS's own example puts an application name in it (B2.23), and ECS has a separate `organization.*` field set (B2.46).
- **Two readings (Inferred).** In Sentry the project, selected by the DSN, is the scope its data is kept under, and release and environment are attributes of the data (B4.19). But Sentry also advises a project per service or component (B4.17, B4.19), so the scope key and a component's identity may be one.
- **Resolved together.** RudderStack resolves a source and its workspace from one write key, or on its reverse-ETL and replay endpoints from one checked source id (C3.5, C3.6, C3.15, C3.17, C3.18; Inferred).
- **In one string, by example only.** One CloudEvents example puts a tenant in a `source` path (B3.29).
- **No tenant concept.** OpenTelemetry (beyond OTEP 4665's motivation, A1.70), Prometheus, statsd, syslog, Snowplow and OpenLineage, in the sources read.
- **Stated reasons.** No source read states why a tenant travels apart from producer labels (C5, "Stated why"). Cortex's reason for adding a tenant label only to results that span tenants is that "series in different tenants might have exactly the same labels" (C5.16).

## Comparables that chose otherwise

### A producer that does not identify itself

- **statsd (A4).** A producer sends a name, a value and a type (A4.1); every producer's values for a name go into one bucket, so counts under one counter name are summed, and a gauge holds the value last set, whoever set it, moved by any signed changes from every producer (A4.3, A4.19, A4.21; Inferred). The nearest reason found is its predecessor's: Flickr's author cared about the total across web servers (A4.9). That this is why statsd leaves the producer out is Inferred (A4, "Inferred why"). A statsd maintainer, answering a request for arbitrary metadata on a metric rather than for producer identity, said such detail belongs in the name, and metadata would add "more overhead than we would benefit from" (A4.14, A4.15). Applying this to producer identity is Inferred. Etsy's announcement gives no reason for leaving out the producer (A4, "No stated rationale found").
- **Prometheus scraping (A2).** The application says nothing about where it sits; the server attaches `job` and `instance`. Stated why: "It’s not for an application to say where it fits in your label taxonomy, that’s for the person running the Prometheus server to configure and different people monitoring the same application may give it different names." (A2.11), and "all service discovery is done in Prometheus, not in exporters" (A2.13). The Pushgateway is the exception, where a pusher names its group (A2.21).
- **A plain Kafka producer (C1).** With neither `client.id` nor `transactional.id`, it states no application identity, and gets `producer-<n>` from a counter local to its process (C1.3, C1.4). The stated purpose of `client.id` is server-side request logging (C1.1).
- **RudderStack's public event endpoints (C3).** A producer presents a write key and states no source of its own; the server resolves the source from the key (C3.5, C3.16). The key belongs to one source, so the producer is identified by a credential rather than not at all: it chose otherwise in where identity is stated more than in whether it is (Inferred). On its reverse-ETL and replay endpoints, registered under `/internal`, a caller names a source id in a header, which the server checks names a configured, enabled source; nothing in that check ties the caller to the source (C3.15, C3.17 to C3.23; Inferred). Segment's library likewise requires a write key (C3.1), but its server was not read, so whether Segment resolves the source the same way is Unverified. No stated why was found.

### Uniqueness by coordination, where most comparables surveyed here avoid it

The survey covered telemetry, logs and data pipelines. Outside it, Apache Pulsar's broker checks a producer's name, and the MQTT protocol has a server check a client's id. Both are listed under "Candidates not examined, or dropped".

- **Kafka (C1).** The broker hands out producer ids, mapped from a user-supplied `transactional.id`, and fences a duplicate. Its stated why is in the KIP-98 design document (C1.14 to C1.20). RFC 9562, by contrast, calls a central registry "NOT RECOMMENDED" (D1.6), and OpenTelemetry's entity model declines to assume a central registry, since many systems rely on one but it must support every scenario (A1.67).

### An id that carries the host

- **UUIDv1 with a hardware MAC address (D1).** Its node field then carries the generating host's MAC address; the RFC also allows a random node value that does not identify the host (D1.11, D1.12). RFC 9562 keeps it for compatibility and gives the costs: an attack surface, and uniqueness "no longer guaranteed" with virtual machines and containers (D1.10).

### Identity derived, not stated

- **OpenLineage datasets (C4).** Names come from physical location, so producers that never coordinate at run time converge on them by following one published convention and, where it allows two formats for one store, the same format (C4.9, C4.11, C4.44). The cost the project records: switching identifier formats leaves old and new lineage unconnected (C4.21).

## Follow-ups only a measurement could settle

None of these was measured. Each names what would be measured and on what data.

1. **How often producer identities collide in practice.** OpenTelemetry's issue #5367 reports colliding identities "in the wild" (A1.43). Measure: on a Prometheus-compatible store fed over OTLP by a fleet whose instance ids are set by SDK default, the share of `job` and `instance` pairs used by more than one live process at once, counted against an independent record of which processes ran, such as the orchestrator's inventory of pods. The share of pairs with more than one `target_info` series at one time is only a lower bound, since two colliding producers whose other resource attributes are equal give one series (A1.37, A1.38).
2. **The cost of an id that is new at every restart.** OpenTelemetry's maintainers name more time series in crash loops (A1.54, A1.57) and a new id per request in shared-nothing runtimes (A1.59). Measure: distinct producer ids, and the series they create, per day, on a Kubernetes cluster's telemetry over a period that includes crash loops and rolling deployments.
3. **Whether platform names are unique enough.** RFC 9562 says MAC addresses are no longer unique in containers (D1.10), and OpenTelemetry says a Collector deriving an id from a pod name "will likely be wrong" (A1.7). Measure: reuse of pod names, host names and container ids over time, on an inventory of a cluster's pods across several weeks, including StatefulSets and restarted pods.
4. **The size of identity carried per item against per batch.** Kafka kept the user's `transactional.id` out of messages because "size is a premium" (C1.19), and OpenTelemetry names the join cost of moving attributes to a side channel (A1.73). Measure: the bytes that repeating producer attributes adds per row against per batch, before and after compression, on sample batches of the shapes in `CONTEXT.md`'s worked examples.
5. **Whether operator-chosen names collide.** CloudEvents, Sentry, Snowplow and Kafka Streams leave uniqueness to whoever chooses the name (B3.4, B4.5, C2.16, C1.26), and Sentry's server merges same-named releases rather than refusing them (B4.42). Measure: duplicate names, and the same name used for different things, across the services that feed one shared collector, on that collector's configuration and data.

## Leads the surveys refuted

The leads were the author's recollections, given to the surveys to confirm or refute. These did not hold, wholly or in part.

- **A mandatory OpenTelemetry `service.instance.id`.** Proposed and not adopted: pull request #3222 was closed unmerged (A1.45), issue #311 is still open, and on 2026-02-02 none of the implementations was on by default (A1.51). Since then the Python SDK has made its detector a default, from 1.43.0 and still at 1.45.3 (A1.82, A1.84), while the SDK's MUST list still leaves the id out (A1.2). The SDK MUST provide only `service.name` and the `telemetry.sdk` group (A1.2). The entity model, in Development, separately bars an observer that cannot supply an entity's identifying attributes from reporting that entity, where more than one observer can report it (A1.78, A1.79).
- **OpenTelemetry wording on restarts.** Not in the current conventions; the 2023 text allowed an id that changes at restart (A1.48), and semconv PR #312 removed it in 2024 (A1.83).
- **An OTEP for the rename to instrumentation scope.** There is none: issue #2203, specification pull request #2276 and proto pull request #362 made the change (A1.26, A1.29).
- **Etsy's 2011 post as statsd's reason.** It gives no reason for leaving out the producer; the nearest reason found, a wish for totals across servers, is in Flickr's 2008 post (A4.9), and reading it as a reason to leave out the producer is Inferred.
- **ECS `service.id` stable across restarts.** The text says it "should be the same for all nodes" (B2.2); stability across restarts is said only by contrast, under `service.ephemeral_id` (B2.5).
- **Elastic's namespace as a tenant.** Not in those words; it is an "arbitrary grouping" (B2.30).
- **CloudEvents `dataschema` as an extension.** It is a core OPTIONAL attribute at `ce@v1.0.2` (B3.9).
- **Sentry.** No `+build` part was found in the suggested release format (B4.5); a session's `sid` is OPTIONAL and `did` is a device or user id (B4.30, B4.31).
- **RFC 5424 and relays.** RFC 5424 specifies no relay behaviour (B1.23); the relay rules quoted are RFC 3164's, which is Informational.
- **Kafka `client.id` generated by default.** Its configured default is the empty string; the producer then fills in `producer-<n>`, or `producer-<transactional.id>` when one is set (C1.2 to C1.4).
- **Snowplow's tracker namespace as required.** "No" in the protocol (C2.4), though the Java tracker requires it (C2.8).
- **Iglu's vendor to prevent collisions.** No stated rationale found (C2).
- **OpenLineage's `Naming.md`.** Marked obsolete at 1.55.0 (C4.22); the current page is `website/docs/spec/naming.md`.
- **`job` and `instance` labels in Mimir's documentation.** Not found in the pages fetched (C5).

## Candidates not examined, or dropped

- **OpenTelemetry.** The Collector's `k8sattributes` and `resourcedetection` processors (leads only; A1.7 covers what the specification says of a Collector); OTEP 4316 (EntityProvider) and specification PR #5361, neither accepted; OpenMetrics `target` info beyond what the compatibility page quotes.
- **Prometheus and Grafana.** The statsd daemon's handling of a type conflict; Mimir's leader-election store and Cortex's HA tracker beyond C5; the Robust Perception blog, a third party; Datadog's host tag and organisation model.
- **Syslog.** The IETF working group's mailing-list archives, which may hold the authors' why for `name@<enterprise number>` and the NILVALUE; RFC 5425, 5426 and 5848, which are about transport and signing; RFC 5424's IANA section and appendix, not read in full.
- **Elastic.** The Elastic APM agent specification, for who sets `service.node.name`; Beats' pull request history, for why it keeps two agent ids; Elasticsearch mapping behaviour when two producers define one field differently.
- **CloudEvents.** The documented extensions, including `sequence` and `partitioning`.
- **Sentry.** Relay's event schema and `getsentry/rfcs`, for server-side normalisation and recorded reasons.
- **Kafka.** KIP-890, about hanging transactions rather than identity; how 4.4.0 allocates producer ids; Confluent Schema Registry beyond its subject strategy, its compatibility setting and its broker-side schema-id check (C1.54 to C1.56).
- **Snowplow.** How the Iglu server handles conflicting schemas.
- **Segment.** Its documentation returned HTTP 403 and was not worked around; only its library code was read.
- **OpenLineage.** Marquez's handling of conflicting facets from two producers; the contents of `spec/registry/`; the other folders under `proposals/`.
- **Apache Pulsar and NATS JetStream.** Research 12 covers them for message ids; not examined again here for producer identity. The first review pointed out that Pulsar's broker refuses a second producer with the same name on one topic, and needs that name for deduplication (`apache/pulsar-site`, `docs/concepts-clients.md`, unpinned `main`). The versioned page for 4.1.x (`https://pulsar.apache.org/docs/4.1.x/concepts-clients/`, "Producer naming"), read at the second review's triage on 2026-12-04, says the same: a name given explicitly may be used by only one producer publishing on a topic at a time, creating a second fails, and explicit names are required for deduplication because Pulsar identifies duplicates by producer name and sequence id. It is not quoted or examined here. It would be a case of uniqueness by coordination, refused when the second producer is created, with a stated reason.
- **MQTT 5.0.** Not surveyed. The first review pointed out two rules in the OASIS standard: a server MUST close an existing connection when another client connects with the same ClientID ([MQTT-3.1.4-3]), and MUST assign a unique ClientID where it accepts an empty one ([MQTT-3.1.3-6]). These were read once at triage on 2026-12-04 and are not quoted here.
- **Grafana Mimir as a separate telemetry entry.** The survey of group A read Mimir's HA and tenant pages as well; those quotations duplicate C5's and were folded into it.

## Ticket 30

Ticket 30 asks the same question about producer identity and a tenant-like key of the systems it surveys, and asks this file to say where the two differ on a system both cover. On 2026-12-04 its research file, `research/30-an-ordered-key-path-in-place-of-a-single-tenant.md`, did not exist in ticket 30's worktree, so there is nothing to compare. Checked again at 09:48 UTC, in ticket 30's worktree and in every branch of this repository (`git log --all`): it did not exist.

## Fit

This section and the one after it were written after the first adversarial review. They cite the sections above by number and by quotation label rather than quote them again. Under `CONTEXT.md`, a comparable **justifies** only with a reason its own authors stated and an argument that the reason fits this client; otherwise it **informs**. The maintainer reads that strictly, as answered in ticket 15 on 2026-11-25: "The stated reason itself must fit; if the fit depends on an Inferred step, the comparable only informs." No proposal is made here, so a verdict says what a comparable's stated reason could be cited for, and how far; it does not say that anything should be adopted. Where a line argues beyond what a source states, the argument is the researcher's.

### The constraints of this client

Taken from the specification (`docs/specs/transect-client.allium`, at commit `bf6deef`), the ticket and `CONTEXT.md`. A leaning is marked as one.

- **K1. Low coordination is standing guidance:** "as much as possible we should strive for coordination free solutions or at least low coordination" (`CONTEXT.md`).
- **K2. Only declaring and establishing may fail loudly.** A refused declaration or establish "fails loudly" (`LoudFailure` in `surface Declaring` and `surface Establishing`). "Opening a handle, closing one and writing never fail and never block" (`NeverFailsNeverBlocks`).
- **K3. A run id is new at every establish.** One establish is one run, and its id is `uuid_v7(now)` (`EstablishProductionCore`). A process that establishes again, or a host that restarts, hands over under a new run id.
- **K4. The hand-over is pushed to a collector the specification excludes.** The push is settled (open question 15); "The collector's internals, publishing, projection and object storage" are excluded (Scope). What a collector knows of its sender beyond the hand-over, such as a credential or a network address, is not stated.
- **K5. An ephemeral pod as the usual host is a leaning,** not a decision (`CONTEXT.md`, "Leanings, not decisions").
- **K6. No declaration is checked across processes.** The ticket words this as "Nothing is checked across processes". A conflicting declaration is refused only within its own confluence (`DeclareTable`), and the maintainer chose for the MVP to keep conflicting versions side by side downstream (`CONTEXT.md`, "Changed definitions"). One check does cross processes, on a storage location rather than a name: "While a live process holds a location, another establish on it fails loudly" (`OneWriterProcessPerInstance`, enforced by a requires in `EstablishProductionCore`). It is made at establish, which K2 allows to fail, and it does not identify a producer.
- **K7. A table is known by its namespace and name within a confluence, and a namespace is a name only,** until open questions 10 and 9 are decided.
- **K8. The hand-over says nothing about its producer today.** It carries the run id and `last_position`, the table definitions and the rows (`surface HandOver`).
- **K9. An in-process library inside a host application,** with one behaviour for Rust and Python, which follows practice where practice exists (`CONTEXT.md`, standing guidance).
- **K10. A tenant is an optional opaque identifier bound on a client handle,** and each row is marked `attributed`, `unattributed` or `untenanted` (`ClientHandle`, `Attribution`). Ticket 30 researches the key itself.
- **The maintainer's note.** The ticket quotes the note of 2026-12-02: each application and each component should be "able to uniquely identify itself in the broader system", where "multiple services" may feed "a single collector and ultimately a single storage system for data lake". It is a wish recorded for research, not a decision, and the collector and the store it names are outside the specification (K4).

### Fit of each comparable

For each comparable: which constraints behind its choices this client shares ("holds"), which it does not ("does not hold"), and the verdict. Each faces the differences the ticket names: K1, K2, K3, K4 and K5. Where an entry does not name K1, K3, K4 or K5, the list after the entries says what the findings show on it for that comparable, or that they show nothing. For K2, each says where a missing or duplicate identity surfaces in that comparable: in the producer at start-up, in the producer while writing, or at a receiver. Where it surfaces at a receiver, whether the producer's own send waits on that error or is told of it was not examined, except where an entry shows the producer's side (A4.13, C1.38). A check at a receiver therefore says nothing about how it would sit with K2, under which a write never fails and never blocks.

- **A1 OpenTelemetry.**
  - Holds: an in-process library inside a host (K9); producers that push to a receiver rather than wait to be scraped (K4). The scope's stated why, to attribute data to the library that produced it and to control it per library (A1.22 to A1.25), is about several libraries emitting through one SDK in one process; whether several libraries or components declare tables through one Transect client is not stated in the specification.
  - Does not hold: the reason given in review for the SDK supplying a baseline identity, by jsuereth, is that "We *cannot* assume an OpenTelemetry collector" (A1.56), one reviewer's comment rather than specification text. Here a collector always receives the hand-over (K4), but whether it can tell one sender from another is not stated, and OpenTelemetry's own conventions advise a Collector not to set the instance id when it cannot determine the instance unambiguously (A1.7); so whether the reason holds turns on what the collector can tell, which is unknown, not on whether a collector is there. The single-writer rule (A1.32 to A1.36) covers every metric data stream in OTLP (A1.32), and gives as its example of harm cumulative sums that appear to reset (A1.33); a Transect row carries a run id and a position, so what a second writer would break is not the same (Inferred). A random instance id (A1.4) and K3's run id both change at a restart (A1.52), but their lifetimes differ: the instance id behaves as one per process start (Inferred, as under A1 "Tying a run"), while a run id is new at every establish, and a confluence whose run has ended may establish again in the same process (`has_run` in `entity Confluence`), so one process can hand over under several run ids. The instance id's known cost, more series after crash loops (A1.54, A1.57), comes with an id that is new at every process start: A1.54 speaks of periodic restarts, not of a kind of host, so it would apply to a process restarting on a long-lived host as well (Inferred), and ephemeral hosts, here a leaning (K5), add restarts of their own (A1.52).
  - K2: a missing `service.name` is filled in by the SDK with `unknown_service:<executable>`, or `unknown_service` when the executable name is not available, not refused (A1.1). Two producers sharing an identity are not detected as such. Where both write one metric stream, the receiver sees two writers, an "error state" it SHOULD resolve by eliminating overlapping points (A1.34, A1.81), so a shared identity shows there only as overlap within a stream (Inferred). Producers that share an identity but write different streams, or whose points do not overlap, meet nothing in that rule (Inferred). On the producer's side, the entity model, in Development, bars an observer that cannot obtain an entity's identifying attributes from emitting telemetry with that entity type, where more than one observer can emit it (A1.78, A1.79); that is a rule on what is emitted, not a failure. Nothing in the producer fails.
  - Verdict: **informs**. Any use of the scope's reason here depends on whether one client serves several components, which the specification does not say (an Inferred step).
- **A2 Prometheus.**
  - Holds: Prometheus's stated reason is about who names a producer: "It’s not for an application to say where it fits in your label taxonomy" and "different people monitoring the same application may give it different names" (A2.11). The maintainer's note has several services feeding one collector and one store, run by whoever runs those.
  - Does not hold: the reason rests on a server that discovers and scrapes its targets (A2.13); here the client pushes (K4) and the collector's internals are excluded, so whether a receiver can attach identity from discovery or transport is not known.
  - K2: a scraped producer states nothing, so nothing in it can fail; a repeated `job_name` fails the server's configuration at load (A2.30). A Pushgateway caller does state a grouping key, whose first label must be `job` (A2.21); the key names a group of pushed metrics, and the project advises leaving the machine or instance out of it for a service-level batch job (A2.20). A push that reuses another's grouping key replaces that group with `PUT`, or the same-named metrics in it with `POST`, and nothing reports the reuse (A2.22, A2.23; Inferred). A push that would make same-named metrics inconsistent is refused with status 400 by default (A2.24); an operator flag moves that check to scrape time, where it fails every scrape while the inconsistent metrics are stored (A2.32). All of these act outside the producer's process.
  - Pushes: the project's stated reason for leaving a machine or instance label out of a service-level batch job's pushed metrics is that "the lifecycle of the Pushgateway as a metrics cache is fundamentally separate from the lifecycle of the processes that push metrics to it" (A2.19, A2.20). What a Transect collector keeps of a sender after the sender is gone is its internals, excluded (K4).
  - Verdict: **informs**. Its reason would apply here only through an Inferred step about what the collector knows of its sender.
- **A3 Datadog.** Holds: platform-supplied tags for containers (A3.3) meet the ephemeral-pod leaning (K5), as a leaning only. Does not hold: an Agent beside every workload is not part of this client's design. The stated why is thin (A3, "Stated why"). K2: no refusal is described. Some missing tags are defaulted, each only under a condition the page states: a log's service falls back to the container's short image name when no Autodiscovery logs configuration is present (A3.7); in a Kubernetes cluster that is one environment, an `env` given to the Agent is the default on APM spans (A3.11, A3.12); and for APM data in containers Datadog sets `version` when the user has not, with Agent 7.52.0 or later (A3.13, A3.14), from the image tag, the Git commit or both, whichever are available (A3.16); the page gives no value for when neither is. Outside those conditions, what follows from a missing tag is not stated (Unverified). Verdict: **informs**.
- **A4 statsd.** Does not hold: its predecessor's reason, a total across machines (A4.9), fits counters summed by name, not rows with positions within a run (K3, K8). The maintainer's reason, overhead of metadata (A4.15), was given about metadata on a metric, not producer identity, and applying it is Inferred. K2: nothing is stated, so nothing can fail; the application "doesn’t care if StatsD is up, down, or on fire" (A4.13). Verdict: **informs**, as the case where a producer does not identify itself.
- **B1 Syslog.** Holds: APP-NAME and MSGID exist "for filtering messages on a relay or collector" (B1.4, B1.11), and a receiver here is a collector (K4). Does not hold: syslog has no acknowledgement and no run (B1.36), where this client confirms positions per run (`surface HandOver`); and filtering at the collector is the collector's internals, outside the specification (K4). Its PROCID is not a reliable sign of a restart (B1.9), where K3 gives a new run id at every establish. K2: every identity field may be the NILVALUE (B1.24, B1.25), so a missing one is not an error. Verdict: **informs**.
- **B2 Elastic Common Schema and Beats.** Holds: Beats keeps an id new at every start beside a persisted one (B2.5, B2.10); K3's run id is also new at every establish, and the specification has no persisted id of the producer (K8). Does not hold: no stated why was found for the pair (B2, "Stated why"); the data-stream reasons (B2.22 to B2.29) are about how Elasticsearch stores and secures data, which here is the store's concern and excluded (K4). Persisting an id on disk across restarts presumes a disk that survives a restart, which an ephemeral pod (K5, a leaning) may not have (Inferred). K2: the identity fields are optional (B2.14, B2.15) and Beats generates its own ids (B2.39 to B2.41). Its start-up can still fail on the persisted id, in the producer at start-up: generating it, or loading or writing `meta.json`, returns an error from the Beat's set-up (B2.51, B2.52); the ephemeral id's generation discards its error (B2.41). No check for a duplicate id was found. Verdict: **informs**.
- **B3 CloudEvents.** Holds: the stated reasons are about the scope of `id`, not a policy for producer names. `duglin`, keeping `id` narrow, said the specification should not be "too prescriptive" (B3.20) and that `id` unique per source is "sufficient for what it's trying to do" (B3.21); the working group's consensus was that `id` + `source` suffice for uniqueness, without adding `type` (B3.22). The published text puts the MUST on the pair, leaves a unique `source` per producer a MAY, and leaves how uniqueness is guaranteed out of scope (B3.1, B3.4, B3.13). That none of this needs a registry is Inferred (B3, "Constraints behind the choice"), so a fit to K1 rests on that step. The dissent, that a producer cannot police an application it does not run (B3.23 to B3.25), applies to a library inside a host it does not control (K9). Does not hold: CloudEvents has no run and no confirmation (B3, "Tying a run"). K2: a duplicate `source` + `id` is not described as an error anywhere read: a consumer "MAY assume" such events are duplicates (B3.1), and the Go SDK notes that it cannot test the uniqueness of `id` (B3.33). A missing REQUIRED attribute is refused in the producer when the application sends the event, in the Go SDK, which validates each event in `Send` before any transport, records an empty `source` as an error and returns it to the caller (B3.31, B3.32); other SDKs were not examined. That one call is both the application's write and its hand to a transport; here a write never fails and returns nothing, and the hand-over is a separate surface (K2, K8), so the Go SDK's send matches neither alone (Inferred). Verdict: **informs**. Whatever their fit to K1, what they would be cited for here (a uniqueness rule for some producer name) is not proposed, and choosing it would be a step this file does not take.
- **B4 Sentry.** Holds: a project per component, for scoping errors and assigning teams (B4.18), speaks to the maintainer's note. Does not hold: the project is a server-side object reached through a DSN (B4.15), which needs a service that hands out projects, against K1; and the event schema is Sentry's, not a producer's tables (B4, "Areas"). A release name chosen twice is merged by the server, not refused (B4.42; Inferred). K2: release and environment are optional on an event (B4.3) and defaulted or guessed (B4.7, B4.24); a reused release name is merged at the server (B4.42; Inferred), so nothing fails in the producer. Verdict: **informs**.
- **C1 Kafka.** Holds: the difficulty the design document names for an id the application generates, that "the application must be responsible for its persistence. In some cases, this is quite difficult" (C1.15), would bear on an ephemeral pod (K5, a leaning). Does not hold: the need behind it, that "A persistent identifier for a producer is essential for transactions to be recoverable across producer sessions" (C1.15). A Transect run id is new at every establish (K3), and the specification states no need for a producer identity that lasts beyond a run, so three lifetimes differ: Kafka's `transactional.id` across producer sessions, a run id per establish, and an OpenTelemetry instance id per start (A1; Inferred). Whether this client needs an identity that lasts beyond a run is not established here. Further, the producer id comes from a broker and a duplicate is fenced by it (C1.11, C1.20), which needs a coordinator, against K1, and the collector's internals are excluded (K4). Kafka needs one writer per transactional id for exactly-once transactions (C1.16); this client confirms positions per run and accepts repeats (`AtLeastOnce`). K2: a missing `application.id` stops a Kafka Streams application at construction, before it starts: the setting is "required with no default value" (C1.25), the constructor parses its configuration (C1.59), and parsing throws for a missing required setting (C1.60). A duplicate `transactional.id` surfaces later, in the older producer, as a `ProducerFencedException` from its transaction calls: beginning a transaction (C1.38), and sending offsets to, committing or aborting one (C1.61). That is while the producer works, after its start. A transactional send of a record can also finish with it, its exception is then thrown by `commitTransaction`, and the producer is left defunct (C1.62 to C1.64); `send` does not list it among the exceptions it throws. Verdict: **informs**.
- **C2 Snowplow.** Holds: the Java tracker's documentation gives the setting, "Snowplow events are designed to be stored in a single data warehouse/lake, regardless of their source", and a separate purpose for each of the two names it requires: the tracker namespace distinguishes "events sent by this specific `Tracker`, if you are using multiple `Tracker` instances within your app", and the app id identifies "events from this specific application, if you are tracking from multiple places" (C2.8). The first separates trackers within one application, the second applications. That is the setting of the maintainer's note. Does not hold: the warehouse is downstream of a collector this specification excludes (K4), and whether that collector would add identity itself is not stated; Snowplow's pipeline validates each event against schemas looked up in configured registries (C2.20 to C2.24), which a self-hosted operator configures and which come with the pipeline for CDI customers (C2.25, C2.26), a coordination point (K1). K2: the Java tracker cannot be constructed without both a tracker namespace and an app id (C2.8), at start-up. Downstream, an event that fails schema validation goes to a separate location (C2.20); that check is of an event's data against its schema, and no check of a missing or duplicate app id or tracker namespace was found (C2, "Uniqueness"; whether an event without `aid` is rejected is Unverified there). Verdict: **informs**. The fit of the stated reason rests on what the collector does, which is outside the specification (an Inferred step).
- **C3 Segment and RudderStack.** Holds: RudderStack resolves the source from a credential presented with each request (C3.5); what a Transect collector knows of its sender beyond the hand-over is not stated (K4). Does not hold: it needs a server-side registry of sources (C3.5, `writeKeysSourceMap`), against K1. No stated why was found. K2: Segment's library refuses to start without a write key (C3.1), at start-up; RudderStack checks the key or source id at its gateway (C3.4, C3.15), on each request. Verdict: **informs**.
- **C4 OpenLineage.** Holds: a run id "must" be a UUID with UUIDv7 recommended (C4.1, C4.2), and K3's run id is a UUIDv7. Does not hold: every OpenLineage run event carries the job it belongs to beside the run id (C4.25), while a Transect hand-over carries the run id and nothing about its producer (K8). The UUIDv7 recommendation's stated reason, a contributor's, merged by the project's reviewers, is index locality and faster queries in a consumer's database (C4.37, C4.39), which the contributor qualified (C4.41) and a reviewer questioned (C4.42); it concerns the receiver's store, which here is downstream and excluded (K4). Its naming reason in the current text is that a naming strategy per resource "ensures that the spec is followed uniformly regardless of metadata producer" (C4.9), on a page that names jobs and runs as well as datasets (`website/docs/spec/naming.md` at 1.55.0, "Job Naming" and "Run Naming"); the older wording, "so we can connect lineage from various sources" (C4.10), survives in the page marked obsolete (C4.22) and, in nearly the same words, in the 2023 blog post (C4, "Stated why"), which is not the specification. For datasets, which several producers read and write, names join only when producers also choose the same format where the convention allows two (C4.21, C4.44); Transect's tables are declared by the client that writes them (K6, K7). K2: `producer` is required by the schema (C4.4); where an event without it is refused was not examined. Verdict: **informs**.
- **C5 Mimir and Loki.** Holds: a tenant kept apart from producer labels (C5.1, C5.3) is one answer to the ticket's last area, and here each row carries its tenant (K10) while the hand-over carries nothing about the producer (K8). That is the current shape of a row, not a choice to keep the two apart: how a tenant would relate to any producer attribution is not specified. Does not hold: the tenant there is the receiver's account, injected by a proxy (C5.2); a Transect tenant is an opaque identifier that application code binds on a client handle (K10), with no account at the collector behind it in the specification. No stated why was found for the header (C5, "Stated why"). K2: a missing `service_name` is filled in (C5.14, C5.15); a request without a tenant fails with 401 in Loki's default mode (C5.24), at the receiver. Verdict: **informs**.
- **D1 UUIDv7 (RFC 9562).** Holds: the RFC's stated reason, that UUIDs give "unique, reasonably short values in distributed systems without requiring coordination" (D1.9), and its statement that neither of its added collision-resistance methods is required (D1.4). The specification makes a new run id at every establish (K3), each "a new UUIDv7" (`uuid_v7(now)`), and K1 prefers what needs no coordination. That a UUID can be made without requiring coordination is the RFC's own words, and its fit to K1 and K3 needs no Inferred step. Nothing beyond that statement is free of one. The specification leaves `uuid_v7` a black box, and the RFC lets an implementation consult a central registry or use another shared-knowledge scheme (sections 6.4, 6.8). So whether a given run id is made without asking anyone, whether making it can fail, and whether a collision is detected belong to an implementation, not to the format. The RFC calls the chance of a collision low where there is "sufficient entropy", growing with the number of generators (D1.3), and makes a cryptographically secure random source a SHOULD (section 6.9); that too depends on the implementation. Research 12 justified the run id as a UUID from the RFC's reason for UUIDs in general, and found that the RFC only informs the choice of version 7 in particular (research 12, "Verdicts"). Its guidance to treat a UUID as opaque, and its statement that the timestamp "does not define anything about the data itself or the application as a whole" (D1.7, D1.8), are the RFC's own. Does not hold: nothing about a producer's name, a component or a tenant. K2: the format requires no exchange with anyone at establish. Whether an implementation's generation can fail was not examined beyond the RFC's own text, which lets a generator asked for too many ids within one clock interval return an error or stall (section 6.1, "Error Handling"); a generator that consults a registry would add an exchange. A duplicate run id is not detected by the format; whether one is detected, at generation by a registry (section 6.4) or anywhere else, depends on the implementation and, downstream, on the collector (K4). Verdict: **justifies**, and only this: that a run id, as a UUID, can be made without requiring coordination (D1.4, D1.9). Separately, and resting on the format alone, such an id has no field that names which application or component made it: it is a timestamp and random bits (D1.1), and the timestamp "does not define anything about the data itself or the application as a whole" (D1.8). The RFC lets an implementation embed a node id for extra collision resistance, and says one that does SHOULD use UUIDv8 (section 6.4). Both statements describe the specification as it stands; neither is a proposal, and neither says how `uuid_v7` is implemented.
  - **The maintainer's note on version 7,** given on 2026-12-04 with the answer that kept this verdict (recorded in the ticket's hand-back): "If it helps or is relevant, note that UUIDv7 is being requested and is required because it is sortable and is generally considered friendly to BTree's (indexes and such).  Which are useful and meaningful properties that, in general, I believe should be maintained unless there's a good reason not to." The RFC's own reason for a time-ordered version is the same property:

    Source: https://www.rfc-editor.org/rfc/rfc9562.txt (quoted as D1.14)

    > UUID versions that are not time ordered, such as UUIDv4
    >        (described in Section 5.4), have poor database-index locality.
    >        This means that new values created in succession are not close to
    >        each other in the index; thus, they require inserts to be
    >        performed at random locations.  The resulting negative
    >        performance effects on the common structures used for this
    >        (B-tree and its variants) can be dramatic.

    Research 12 found that this reason informs the choice of version 7 only, because it applies "only if something sorts or indexes by run id, which no decision says" (research 12, "Verdicts"). The maintainer's note states that sortability and index-friendliness are wanted; it bears on that condition. It is recorded here as the maintainer's note, not as a decision record, and the verdict above, which is about the run id as a UUID, is unchanged.

**K1, K3, K4 and K5 where an entry above does not name them.** Each line cites the findings above. None of it is a verdict.

- **A1.** K1: no registry and no coordination appear in the files read; an instance id is generated (A1.4), and the global uniqueness of the name, namespace and instance id triplet is an obligation on whoever sets them (A1.3); an open issue records triplets that in practice do not identify a resource (A1.41).
- **A2.** K1: the producer asks no one; a `job_name` is unique within one server's configuration, checked when it loads (A2.30), and `instance` is the scraped address unless relabelling sets it, with no registry or generated id (A2.31; Inferred). K3: there is no run or session id (A2, "Tying a run"), and a restart at the same address continues the same series (Inferred, same place), so the identity a server gives a target does not change at a restart, where a run id changes at every establish. K5: the findings say nothing on ephemeral hosts.
- **A3.** K1: the tags come from the workload's environment variables or orchestrator labels (A3.3), and no registry is described; uniqueness of `service` across a fleet is not spoken to (A3, "Areas"). K3: no run id (A3, "Areas"). K4: the Datadog Agent detects the tags and applies them to the data it collects from containers (A3.3); what a Transect collector reads of its sender is not stated, and its internals are excluded (K4).
- **A4.** K1: the producer states nothing (A4.1), so it has nothing to coordinate. K4: the application sends to a daemon and "doesn’t care if StatsD is up, down, or on fire" (A4.13), as this client pushes to a collector; what the daemon does with a name, aggregating every producer's values into one bucket (A4.3), would here be the collector's internals, excluded (K4). K5: the findings record only that DogStatsD added a container-id field so that its Agent can attach the producer's identity (A3.8).
- **B1.** K1: nothing in the header is unique by construction; HOSTNAME leans on DNS (B1.2), and the IANA registry behind enterprise numbers (B1.35) qualifies structured-data names (B1.14), not senders. K5: the findings say nothing on ephemeral hosts.
- **B2.** K1: ECS leaves uniqueness to the operator or the shipper (B2, "Uniqueness and coordination"), and Beats generates both of its ids without coordination (B2.39 to B2.41).
- **B3.** K3: CloudEvents has no run or session concept (B3, "Tying a run"; B3.14), so nothing there corresponds to a run id. K4: an intermediary acting for a source keeps the source's attributes, and one that changes an event's data may be a new source (B3.16, B3.17); here what a collector does to what it receives is its internals, excluded (K4). K5: the findings say nothing on ephemeral hosts.
- **B4.** K3: a session carries an optional client-generated `sid` beside a required release (B4.30, B4.32); a session spans the whole application run in application mode, or one HTTP request or RPC call in server mode (B4.35), while a Transect run spans one establish, and one process may establish more than once (K3); neither mode's span is a run's, though an application-mode session and a process that establishes once would cover the same time (Inferred). K4: a DSN tells the SDK where to send events so that Sentry associates them with a project (B4.15), which is done at the receiver; here the receiver's internals are excluded (K4). K5: the findings say nothing on ephemeral hosts.
- **C2.** K3: `sid` is a user's visit on the web, not a process run, and no per-process run id was found (C2, "Areas"). K5: the findings say nothing on ephemeral hosts.
- **C3.** K3: RudderStack's gateway records a job-run id, taken from a request header or, when the request's first event carries a non-empty one, from that event (C3.24 to C3.29), beside the source it resolved; who generates it, what a run is and how long it lasts were not examined (C3, the note after C3.29, and "Areas"). K5: the findings say nothing on ephemeral hosts.
- **C4.** K1: the client generates the run id as a UUID (C4.2); dataset names are meant to converge by a published convention rather than a registry (Inferred; C4, "Inferred why"), and a registry of producer names is proposed (C4.29, C4.30). K5: the findings say nothing on ephemeral hosts.
- **C5.** K1: the tenant is injected by a reverse proxy that authenticates requests (C5.2), and deduplicating a redundant pair needs a key-value store "to coordinate which replica is currently elected" (C5.20), both at the receiver. K3: run or session ids are not spoken to (C5, "Areas"). K4: the tenant and the deduplication are applied at the receiver and its proxy (C5.1, C5.2, C5.20), which here would be the collector or the store, both excluded (K4). K5: Cortex's guide shows a pod name as a replica's value (C5.9); nothing else bears on ephemeral hosts.
- **D1.** K4: the RFC speaks of many generators storing ids "in a common location" (D1.3), and a UUIDv7 is a timestamp and random bits that name no generator (D1.1, D1.8); the passages quoted say nothing of how a receiver tells generators apart. K5: among its reasons for leaving the host out of the id, the RFC names containers, in which a MAC address is no longer unique (D1.10); it says nothing else of ephemeral hosts.

## What the findings bear on in the specification

This section reports what the evidence bears on. It recommends no identity scheme and no field, and decides nothing. Open questions are named by number and gist as worded at `bf6deef`.

### `surface HandOver`

- **Today.** A hand-over carries the run id and `last_position` once per run, each table's definition, and the rows (K8). By the RFC's own text a UUIDv7 run id is a timestamp and random bits, with no field that names its producer (D1.1), and a reader is asked to treat it as opaque (D1.7); its timestamp, with an embedded counter, signals the order of creation and "does not define anything about the data itself or the application as a whole" (D1.8); the counter is optional (section 5.7), and an implementation may alter the timestamp, with no guarantee of how close it is to the actual time (section 6.1). Two ids made in one millisecond without a counter, or by generators whose clocks differ, need not sort in the order they were made (Inferred).
- **What the comparables do with the same gap.** They range from nothing (statsd, A4.1), through identity attached by the receiver or the platform (Prometheus, A2.2; Datadog's Agent, A3.3), identity resolved from a credential (RudderStack, C3.5) and identity stated once per batch beside its data (OpenTelemetry's Resource and scopes, A1 "On the wire"), to identity stated on every message (syslog, B1; CloudEvents, B3.1; ECS, B2.42). Several keep the software that sends apart from the application (A1.17, B4.9, C3.3, C4.6).
- **Not known.** What the collector, which is excluded (K4), knows of its sender apart from the hand-over, such as a credential, a network address or its own configuration. Several comparables rely on exactly that (A2, A3, C3, C5), so whether the hand-over is the only place a producer could be named is not settled by the specification.

### Open question 9: whether a namespace promises anything beyond a name

- Namespaces in the comparables that promise more than a name: OpenTelemetry's `service.namespace` groups services, with names "expected" to be unique within it (A1.8); Elastic's `data_stream.namespace` groups data and is used for access control and retention (B2.27, B2.31); OpenLineage's job namespace is set by configuration or the scheduler, with job names unique within it (C4.7, C4.8); syslog's `@<enterprise number>` and CloudEvents' reverse-DNS prefix name the organisation that defines a name (B1.14, B3.8); Snowplow's schema vendor names who authored a schema and becomes part of a warehouse name (C2.10 to C2.12).
- What it touches here: a Transect namespace is a name only (K7). Some group producers or scope their names without themselves identifying a producer: OpenTelemetry's groups services, for example by owning team (A1.8), and OpenLineage's scopes job names and is usually set in client configuration (C4.7). Some name the author of a definition (B1.14, B3.8, C2.10), and one groups stored data (B2.19). They are different promises; the findings do not show which, if any, a Transect namespace would make.

### Open question 10: one namespace per table, and a default namespace

- Defaults the comparables use for a missing name or grouping: `unknown_service:<executable>`, or `unknown_service` when the executable name is not available (A1.1), `unknown_service` (C5.15), `default` for an Elastic namespace (B2.19), `generic` for a dataset (B2.18), `production` for Sentry's environment (B4.7). OpenTelemetry treats an unspecified namespace as "simply one more valid namespace" (A1.8). Marquez, an OpenLineage backend, listed a `default` namespace for metadata "not belonging to a user-specified namespace" in a 2023 project blog post (C4.46); the OpenLineage specification read names no default job namespace (C4).
- On whether every table belongs to exactly one namespace: in the comparables read, a job, a dataset or a service is identified by one namespace together with a name (C4.7, C4.11, A1.8), and Elastic names a data stream by one type, dataset and namespace (B2.17). OpenLineage records that one dataset named in two formats is not joined (C4.21, C4.44), and the 2023 blog post mentions a facet that gives a dataset alternative names, which was not examined. No search was made here for an object placed in several namespaces at once. Research 21 also bears on open question 10.
- What it touches here: every declaration names a namespace today (K7). The defaults above are for producer identity or stored-data grouping, not for a table's namespace; whether a Transect namespace is either is open question 9.

### Open question 13: whether a declaration carries a version or a definition hash

- Where a comparable has both, the version of a producer and the version of a definition are separate things. A producer's version: OpenTelemetry's `service.version` (A1, Recommended), Sentry's release (B4.5), Datadog's `version` (A3.2), syslog's `swVersion` (B1.20). A definition's version: CloudEvents' `dataschema`, which "SHOULD" change on an incompatible change (B3.9), and its advice to change `type` (B3.18); syslog's rule that a defined name never changes and a new one is made instead (B1.16); Snowplow's schema version, which a schema's URI carries in full (C2, before C2.10) and a warehouse column or table name carries as the major version on most loaders, or in full on BigQuery Loader 1.x (C2.11, C2.12, C2.27). Kafka Streams, which has no definition version, advises changing `application.id` when an application is updated, "unless you want to reuse the existing data in internal topics and state stores" (C1.28); the id's stated use is to isolate the application's resources from others' (C1.27), so the id changes with an update when state should not carry over, not with a version as such (Inferred).
- What it touches here: open question 13 asks about a declaration's version. The findings show that a producer's version is a separate thing wherever a comparable has both. They bear on a definition's version as evidence, without settling whether a declaration should carry one. Snowplow names a warehouse column or table by vendor, name and major version, so that, inferred from C2.11 and C2.12, two definitions at different major versions land apart and two at one major version share one; BigQuery Loader 1.x names by the full version instead (C2.27). On Redshift, from RDB Loader 6.0.0, a breaking change within one major version is the exception: the loader puts it in a separate table whose name carries the offending version and a hash code of the schema, and older loaders halt (C2.28 to C2.30). CloudEvents and syslog tie an incompatible change to a new version or a new name (B3.9, B3.18, B1.16). What a comparable does when two producers define one name differently, from refusing a push (A2.24) to letting the later replace the earlier (C4.16) or checking compatibility under a subject (C1.32), is under "Names that stay distinct downstream".
- The limits: Snowplow's naming and the handling of conflicting definitions act in a receiver or a store, which here is the collector or the store, both excluded (K4); and the maintainer chose for the MVP to check no declaration across processes and keep conflicting versions side by side downstream (K6). On a definition hash, ECS's section records looking, and finding none (B2, "Areas"), and Snowplow's Redshift loader puts one in the name of a table it creates for a breaking change (C2.29), downstream, with nothing on the page having a producer state it; for the other comparables whether one was looked for is not recorded, so the findings neither show nor rule out a hash that a producer states.

### Open question 15: the form a hand-over is carried in

- Where identity sits in what is sent: once per batch beside the data (OpenTelemetry, A1 "On the wire"), on every event (B1, B3, B2), in a credential or header outside the payload (C3.5, B4.15, C5.1), or inside a session the receiver holds (C1.7). Two costs are stated by the comparables' authors: Kafka kept the user's id out of messages because "size is a premium" (C1.19), and OpenTelemetry names the join cost of sending identity on a side channel (A1.73). Neither was measured here (follow-up 4).
- Comparables also send without identity, or keep part of it out of what is pushed. A statsd producer sends a name, a value and a type (A4.1). A scraped Prometheus target states nothing, and the server attaches `job` and `instance` (A2.2, A2.11). Prometheus advises that a service-level batch job's pushed metrics carry no machine or instance label, because the Pushgateway's lifecycle as a cache is separate from that of the processes that push to it (A2.19, A2.20). Their limits: statsd's reason is Inferred (A4); Prometheus's rests on a server that discovers and scrapes its targets (A2.13); and the Pushgateway advice still keeps `job` in the grouping key (A2.21). What a Transect collector keeps of a sender after the sender is gone is excluded (K4).
- What it touches here: the push is settled and the form is open. The findings bear on where in a form identity can sit, and show forms that carry none; they do not settle whether a hand-over should.

### Open question 20: names allowed, and a column name that collides with a field the client adds

- Two receivers rename a producer's label that meets one they add, each in one setting. Prometheus, at a scrape, renames a scraped label that conflicts with a server-side target label to `exported_<name>` by default (A2.4). Loki adds a synthetic `__tenant_id__` label to the results of a query that spans more than one tenant, does not store it with the data, and in those results prefixes a stream's own `__tenant_id__` with `original_` (C5.12, C5.13); the rule is for query results, not for data as ingested. Prometheus's exporter guide asks producers to avoid names "likely to clash with target labels" (A2.14).
- Prevention, rather than renaming, appears in two further forms. By naming: ECS calls nesting custom fields under a proper name "a relatively safe approach" (B2.34), and says capitalising them "virtually guarantees that custom fields will not conflict with future ECS fields" (B2.35); the fields guarded against are ones the schema may add later, not ones a receiver adds, and ECS also points to renaming at ingest to resolve a conflict (B2.36). By structure: Snowplow's 2014 design post moved a JSON's own properties inside a `data` field, and its authors gave the reason: "This sandboxing will prevent any accidental collisions should the JSON already have a schema field" (C2.18). That is a field a wrapper adds beside the producer's data, in a JSON envelope.
- What it touches here: research 21 covers collisions with the fields the client adds today (`surface HandOver`). The renaming rules above (A2.4, C5.13, B2.36) are made by a receiver, each for its own case: target labels at a scrape, a synthetic label in query results across tenants, and a processor offered to resolve a field conflict at ingest; none is stated for every field a receiver adds. The preventions (A2.14, B2.34, B2.35, C2.18) act where a name or a payload is shaped, and show that comparables keep a collision from arising as well as resolve it after it does. They bear on both halves of open question 20 as evidence without settling either, and do not settle which fields this client adds or the form a hand-over takes (open question 15). On the other half, which names are allowed and which columns may form a key and in what order, research 21 is the research. The findings here hold only incidental limits on producer names, such as syslog's printable US-ASCII header fields of bounded length (B1.24, B1.25) and Snowplow's tracker namespace, any string without a colon or semicolon (C2.5). The surveys here did not look at key columns.

### Open question 25: whether a hand-over also carries the stored position

- The findings say what a consumer can tell from a run id alone: an order of creation, within limits, from a UUIDv7's timestamp, which signals that order together with an embedded counter (D1.8), where the counter is optional (section 5.7) and an implementation may alter the timestamp (section 6.1), so ids made within one millisecond, or by generators whose clocks differ, need not sort in the order they were made (Inferred); and not which producer made it, since the format has no field for one (D1.1); the RFC, OpenTelemetry and CloudEvents each ask that such an id be treated as opaque or used only for uniqueness (D1.7, A1.5, B3.14). They say nothing about a stored position.
- What it touches here: little, on one assumption. Positions and their confirmation belong to one run (`surface HandOver`, `ConfirmPosition`), so for a run the collector already tells apart, a producer's name adds nothing to whether rows above the stored position are still waiting or lost (open question 25). Telling runs apart by run id alone rests on run ids not colliding, which the RFC makes unlikely, not impossible (D1.3); how a collector tells one run from another is not specified (K4).
