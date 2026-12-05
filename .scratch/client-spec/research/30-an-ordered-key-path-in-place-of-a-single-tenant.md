# Research: an ordered key path in place of a single tenant

- **Ticket:** `issues/30-research-an-ordered-key-path-in-place-of-a-single-tenant.md`. It bears on open questions 2, 4, 9, 10 and 20 of `docs/specs/transect-client.allium`.
- **Sources read:** 2026-12-04 and 2026-12-05 (UTC) (2026-12-03 and 2026-12-04 in the researcher's local time).
- **Web research:** authorised by the maintainer on 2026-12-03 for this ticket, for the agent working it, its survey subagents and its reviewers.
- **State of this file:** complete, handed back on 2026-12-05 (UTC). The findings (up to "Follow-ups only a measurement could settle") passed key moment 1 adversarial review in two rounds (`55f1fe9`, `9d9a909`, `d3919bc`). The Ticket 31 comparison, "Fit", "What would change here", and "What the findings bear on in the specification" were added at `4eed28e` and reviewed at key moment 2 in two rounds (`4eed28e`, `a836ee3`, and this final revision). This file recommends no design, chooses no name, ranks no terms and resolves no open question.

## How the sources were checked

Primary sources were gathered across three groups of comparables (multi-level scope keys and flat-scope dissent; levels reaching columns and client-side bound context; levels reaching storage paths and end-to-end pipelines) plus terminology sources. Every cited external source was fetched independently into `ai_tmp/client-spec-research/30/sources/author/cache/` and checked by `check_quotes.py`:

- source and documentation files in Git repositories at a release tag or commit SHA resolved on 2026-12-04 or 2026-12-05 (UTC), fetched through `raw.githubusercontent.com` and cited at `https://github.com/<owner>/<repo>/blob/<ref>/<path>`;
- GitHub issues, pull requests and single comments fetched through the GitHub REST API (`gh api`, read-only GETs), with single-comment citations checked against that comment's body alone;
- Apache JIRA issues fetched through JIRA's REST API;
- vendor and standards pages fetched as HTML with tags stripped (honouring `<meta ... charset=...>` declarations, such as `windows-1252` on the OASIS MQTT 5.0 page) and PDFs extracted with macOS PDFKit (`pdftext.swift`).

Every Markdown blockquote (`>`) in this file is preceded by a `Source: <url>` line and verified by machine as an exact or whitespace-collapsed substring of the independently fetched text for that URL. Quotations of repository files (the specification, glossary, brief, ticket and earlier research) and of the maintainer's note are written inline with commit `bf6deef` line numbers and checked by `check_local.py` against `git show bf6deef:<path>`.

Every quoted person is labelled by origin: vendor or official project documentation counts as the authors' words; GitHub issue and pull request speakers carry their login, GitHub `author_association` as fetched, and any role recorded in the project's own files; users and contributors outside the maintainers are labelled as such and not treated as the authors' stated why. Anything worked out by the researcher is labelled **Inferred**. Anything unconfirmed by a primary source is labelled **Unverified**.

## The maintainer's note, and the shape looked for

On 2026-12-02 the maintainer wrote a note (recorded verbatim in `.scratch/client-spec/issues/30-research-an-ordered-key-path-in-place-of-a-single-tenant.md` L11): "For the whole tenant idea, maybe we should consider doing an array path-based key thing. Or at least for the user, it would maybe be an ordered key map? And then, optionally, it could they could end up being translated to additional fields or columns. And then, if a collector ends up dumping them out to a data lake or Iceberg or Duck Lake or something, the map could end up producing a Hive format in object storage or something? Maybe overall we drop the notion of tenant here and instead just refer to it as like a bounded context or something (as a more general concept)? I think it'd be good for us to do some research and look for prior art on this. And if not, if we can't find prior art on this specific idea or design, then the prior art could at least help to inform the terminology or naming."

The ticket asks for prior art across six areas, which structure the evidence below:

1. **The shape of the scope key:** whether a scope is one flat value or several levels; whether levels are ordered; whether the shape is a positional path (`a/b/c`) or a named key-value map; whether the number of levels is fixed or free; who names the levels (system, operator, or application); and whether the scope is bound on a context/handle, named per write, or both with an override.
2. **Levels and columns:** how comparables materialize scope or path levels into fields or columns, whether that is optional, and what happens when a level's name collides with a data column or field name.
3. **Levels and storage paths:** how levels map to Hive-style partition paths (`key=value/`), Apache Iceberg, DuckLake, Delta Lake and cloud object storage, and what authors state about four costs: high cardinality, many small files, renaming or reordering a level, and changing a partition scheme over time.
4. **Terms:** what primary sources call such keys and levels, including Eric Evans's "bounded context", what each term means in its defining source, and how that meaning compares with this use.
5. **A producer's identity as levels:** whether each comparable carries the identity of the producing application, service or component as levels of the same scope key or as a separate key, and why.
6. **The design as a whole:** whether any single system combines (a) an ordered multi-level scope key set by a producer/client, (b) optional materialization into fields or columns, and (c) mapping into Hive-style object-storage paths downstream.

## What the specification proposes

All repository quotations below are checked against commit `bf6deef`.

- **Scope boundary (`Includes` and `Excludes`).** "tenant binding and tenant marking" are listed under `Includes` (`docs/specs/transect-client.allium` L32). Under `Excludes`: "The collector's internals, publishing, projection and object storage." (`docs/specs/transect-client.allium` L40)
- **A tenant is one opaque identifier.** `ClientHandle` has `tenant: String?` commented as "an opaque identifier (open question 2)" (`docs/specs/transect-client.allium` L216). Open question 2 states: "Until decided, a tenant is an opaque identifier and only an absent one is no tenant." (`docs/specs/transect-client.allium` L1491)
- **Table tenant scope.** `TableDefinition` includes `tenant_scope: TenantScope?` (`docs/specs/transect-client.allium` L99), where `enum TenantScope { tenant_scoped | tenant_free }` (`docs/specs/transect-client.allium` L127). `DeclareTable` requires `definition.tenant_scope != null` (`docs/specs/transect-client.allium` L451), and `DeclaredTablesStateTheirTenantScope` asserts `table.definition.tenant_scope != null` (`docs/specs/transect-client.allium` L1138-L1141).
- **Row attribution.** `enum Attribution { attributed | unattributed | untenanted }` (`docs/specs/transect-client.allium` L134), commented as "attributed: it carries the tenant that was bound. unattributed: its table is tenant-scoped and no tenant was bound. untenanted: its table is tenant-free." (`docs/specs/transect-client.allium` L131-L133). `OnlyAttributedRowsCarryATenant` enforces `(row.attribution = attributed implies row.tenant != null) and (row.attribution != attributed implies row.tenant = null)` (`docs/specs/transect-client.allium` L1071-L1075), and `TenantFreeTablesStoreNoTenant` enforces that `untenanted` holds if and only if `not row.counters.table.is_tenant_scoped` (`docs/specs/transect-client.allium` L1077-L1081).
- **Handle binding and write override.** `ClientHandle` "scopes a tenant binding and holds no rows" (`docs/specs/transect-client.allium` L211). `OpenClientHandle` takes `tenant?` and never fails or blocks (`docs/specs/transect-client.allium` L584-L588). `InheritedConfluenceCarriesState`, which runs on the copy `ForkCopiesConfluence` creates, gives each inherited open handle its parent's `handle.tenant` (`docs/specs/transect-client.allium` L559-L567, L578-L579). On `ApplicationWrites(app, handle, table, values, tenant?)`, both `AcceptRow` and `AcceptRowOnFakeCore` resolve `let bound = tenant ?? handle.tenant` (`docs/specs/transect-client.allium` L694, L729), documented as "The tenant is the one the write names, else the one its handle bound." (`docs/specs/transect-client.allium` L684).
- **Dropped tenant and unattributed rows.** For a tenant-free table, `drops_tenant` is `not table.is_tenant_scoped and tenant != null` (`docs/specs/transect-client.allium` L697, L732): "A tenant-free table stores none, and its handle's tenant is not applied." (`docs/specs/transect-client.allium` L684-L685). An explicit tenant on a write to a tenant-free table is counted in `TableCounters.tenant_dropped` (`docs/specs/transect-client.allium` L300), recorded on `Row.tenant_dropped` (`docs/specs/transect-client.allium` L340) and `RecordedWrite.tenant_dropped` (`docs/specs/transect-client.allium` L388), and logged via `FailureKind.tenant_dropped` (`docs/specs/transect-client.allium` L148) at `WARNING` pending open question 33 (`docs/specs/transect-client.allium` L1421-L1425, L1517). A tenant-scoped write with `bound = null` is kept, marked `unattributed`, and counted in `TableCounters.unattributed` (`docs/specs/transect-client.allium` L299, L716-L717).
- **Slot identity.** Vocabulary defines `slot` as "one key of a keyed state table, within one tenant marking" (`docs/specs/transect-client.allium` L56-L57). `Row.shares_slot_with(other)` checks `attribution = other.attribution and (attribution != attributed or tenant = other.tenant)` (`docs/specs/transect-client.allium` L357-L361).
- **Hand-over and fake-core surfaces.** `surface HandOver` exposes `c.table.definition.tenant_scope` per table and `row.attribution`, `row.tenant` beside `row.values` (`docs/specs/transect-client.allium` L1318, L1326-L1328); `Row.tenant_dropped` is "not handed over" (`docs/specs/transect-client.allium` L340). `surface FakeCoreRecords` exposes `write.attribution`, `write.tenant` and `write.tenant_dropped` (`docs/specs/transect-client.allium` L1481-L1483).
- **Glossary (`docs/project/glossary.md`).** `Namespace`: "A name that groups tables." (`docs/project/glossary.md` L33). `Tenant`: "An opaque identifier a row may be attributed to. A table is tenant-scoped or tenant-free." (`docs/project/glossary.md` L34). `Unattributed`: "A row of a tenant-scoped table written with no tenant bound. It is kept and never given to any tenant." (`docs/project/glossary.md` L35). `Dropped tenant`: "A tenant an accepted write named for a tenant-free table. The row is kept without it, and the write is counted and logged." (`docs/project/glossary.md` L36).
- **Design brief (`rough_ideas.md`).** Lists "**Per-tenant segmentation** of runtime data on a platform, where sending data to the wrong consumer is costly." (`rough_ideas.md` L15), records "Shared files with a tenant column" with an optional projection service writing tenant-specific files (`rough_ideas.md` L41), and describes tenant stamping as "Explicit on every write, and/or structlog-style binding" (`rough_ideas.md` L42).

---

## Group A: multi-level scope keys and flat-scope dissent

### A1. Grafana Mimir, Grafana Loki and Cortex (flat tenant ID)

**What it does.** Read on 2026-12-04 and 2026-12-05 (UTC) at Grafana Mimir `mimir-3.2.7`, Grafana Loki `v3.7.11` and Cortex `v1.22.0` (earlier research in `.scratch/client-spec/research/02-a-tenant-named-for-a-tenant-free-table.md` covered multi-tenancy-off handling; all tenant-ID docs below were fetched again at current tags). Each of the three systems represents a tenant as a single flat opaque string supplied per HTTP request via the `X-Scope-OrgID` header (not a hierarchy). Length is capped at 150 bytes/characters and the allowed character set excludes `/` and spaces; `.` and `..` are forbidden.

Source: https://github.com/cortexproject/cortex/blob/v1.22.0/docs/guides/tenantID-naming-conventions.md

> The tenant ID (also called "user ID" or "org ID") is the unique identifier of a tenant within a Cortex cluster. The tenant ID is opaque information to Cortex, which doesn't make any assumptions on its format/content, but its naming has three limitations:

> All other characters are not safe to use. In particular, slashes `/` and whitespaces (` `) are **not supported**.

Source: https://github.com/grafana/mimir/blob/mimir-3.2.7/docs/sources/mimir/configure/about-tenant-ids.md

> Tenant IDs must be less-than or equal-to 150 bytes or characters in length and can only include the following supported characters:

> For security reasons, `.` and `..` aren't valid tenant IDs.

Source: https://github.com/grafana/loki/blob/v3.7.11/docs/sources/operations/multi-tenancy.md

> Requests to the Loki API should include an HTTP header (`X-Scope-OrgID`) that identifies the tenant for the request. Tenant IDs must not be longer than 150 bytes and can only include a specific set of characters; see [Restrictions](#restrictions) below for the full rules. Operators are recommended to use a reasonable limit for uniquely identifying tenants; 20 bytes is usually enough.

Mimir's guide asks for the header to be injected by an authenticating reverse proxy, and also documents setting it directly in a sender's remote-write configuration:

Source: https://github.com/grafana/mimir/blob/mimir-3.2.7/docs/sources/mimir/manage/secure/authentication-and-authorization.md

> To protect Grafana Mimir from accidental or malicious calls, you must add a layer of protection such as a reverse proxy that authenticates requests and injects the appropriate tenant ID into the `X-Scope-OrgID` header.

Cross-tenant query federation lets a query request join several flat tenant IDs with `|` in `X-Scope-OrgID` (query-side only; ingestion still targets a single tenant). On multi-tenant queries in Loki, Loki adds `__tenant_id__` to results and renames a colliding stream label:

Source: https://github.com/grafana/loki/blob/v3.7.11/docs/sources/operations/multi-tenancy.md

> If the label `__tenant_id__` is already present in a log stream, it is prepended with the string `original_`.

**Stated why.** For why query-side federation was added, Christian Simon (`simonswine`, proposal author) wrote in Cortex's accepted proposal (whose "Alternatives considered" compare where to aggregate, in PromQL API clients or in the query frontends, not a hierarchy of tenants):

Source: https://github.com/cortexproject/cortex/blob/v1.22.0/docs/proposals/cross-tenant-query-federation.md

> Adopting a tenancy model within an organization with each tenant representing a department comes with the disadvantage that it will prevent queries from spanning multiple departments. This proposal tries to overcome those limitations.

For security restrictions on `.` and `..`, Mimir's docs state "For security reasons" (above). Cortex's naming guide lists four invalid tenant IDs, naming the directory or file each would be, and states no reason; the **Inferred** paragraph below reads one from those names:

Source: https://github.com/cortexproject/cortex/blob/v1.22.0/docs/guides/tenantID-naming-conventions.md

> - Current directory (`.`)
> - Parent directory (`..`)
> - Markers directory (`__markers__`)
> - User Index File (`user-index.json.gz`)

**Inferred.** The forbidden characters (`/`, `.`, `..`) and reserved filenames (`__markers__`, `user-index.json.gz`) reflect that the tenant ID is interpolated directly into object-storage paths and filesystem directory names (`<bucket>/<tenant>/...`), so path traversal or extra path segments would collide with storage layout.

**No stated rationale found.** Across 22 GitHub issue and PR searches across `grafana/mimir`, `grafana/loki`, `cortexproject/cortex` and `grafana/tempo` (`ai_tmp/client-spec-research/30/survey/A-search-log.md`, queries 1–22), no maintainer statement was found explicitly declining a multi-level or nested tenant hierarchy on ingestion. In `grafana/loki#7356` (requesting `*` wildcard queries over `X-Scope-OrgID`), `jeschkies` (GitHub `CONTRIBUTOR`, not listed as a maintainer in the checked record) explained why wildcard tenant enumeration is hard:

Source: https://github.com/grafana/loki/issues/7356#issuecomment-2318247502

> @diranged, yes. As funny as it sounds Loki has no index of all tenants. IIRC a tenant is just a prefix. So Loki would have to scan a whole bucket.

**Constraints.** Shared multi-tenant HTTP ingestion clusters backed by object storage where each tenant's blocks or chunks live under its own top-level prefix (stated for Loki and Cortex, read in Mimir's code; C9), with no central relational tenant catalog.

**Costs and dissent.** Users repeatedly requested wildcard or prefix tenant queries (`grafana/loki#7356`, open with 23 comments; community PRs `#20690` closed and `#21230` open) because enumerating flat tenants with `|` requires updating datasource configurations whenever a tenant is added.

**Producer identity.** Two separate mechanisms. Tenant ID is carried out-of-band in `X-Scope-OrgID`; the producing application, service or instance is carried in Prometheus metric labels or Loki stream labels (`job`, `instance`, `service_name`). Why the two are kept apart was not searched for here; the "No stated rationale found" above concerns a nested tenant hierarchy, not this.

**Whole design.** Has neither (a) a multi-level key nor (b) optional column materialization (the tenant is not stored as a series/stream label at write time; query federation adds `__tenant_id__` only on multi-tenant reads); its only form of (c) is a single-level `<tenant>/` storage prefix, stated for Loki and Cortex, read in Mimir's code (C9).

---

### A2. Kubernetes namespaces and the Hierarchical Namespace Controller (flat namespaces)

**What it does.** Read on 2026-12-04 and 2026-12-05 (UTC) from Kubernetes's archived namespace design doc (`kubernetes/design-proposals-archive` commit `acc25e1`), `kubernetes/website` commit `40a05bf`, `kubernetes/kubernetes#84057`, `kubernetes-sigs/hierarchical-namespaces` commit `edf6ade`, and `kubernetes/org#5484`. A Kubernetes `Namespace` is a single flat string scoping namespaced resources within a cluster. The Hierarchical Namespace Controller (HNC) was a Kubernetes SIG subproject that layered parent-child relationships on top of flat namespaces using CRDs, annotations and labels, propagating RBAC and policies down a tree.

**Stated why.** The Kubernetes design proposal defines namespaces as a flat scope for isolating user communities:

Source: https://github.com/kubernetes/design-proposals-archive/blob/acc25e14ca83dfda4f66d8cb1f1b491f26e78ffe/architecture/namespaces.md

> A single cluster should be able to satisfy the needs of multiple user communities. Each user community wants to be able to work in isolation from other communities. Each user community has its own:

When a user requested native nested namespaces in `kubernetes/kubernetes#84057`, `liggitt` (GitHub `MEMBER`) closed the issue, stating the architectural cost and inviting a KEP:

Source: https://github.com/kubernetes/kubernetes/issues/84057#issuecomment-543419074

> Thanks for the feature request, but this is effectively requesting restructuring the entire Kubernetes API, and is unlikely to make progress as an issue. A proposal that works through the design along with the implications of such a change (which are numerous) can be opened as a [KEP](https://github.com/kubernetes/enhancements/tree/master/keps#kubernetes-enhancement-proposals-keps).

HNC's own concepts guide states both why hierarchies help and why a single hierarchy breaks down when dimensions are orthogonal:

Source: https://github.com/kubernetes-sigs/hierarchical-namespaces/blob/edf6ade7102815f97fdaff86bc9acae0039d565e/docs/user-guide/concepts.md

> Hierarchies are ideal for expressing ownership and applying default policies but they are unidimensional - a namespace may only have one parent. However, the real world is multidimensional; you might want to apply one set of policies to a namespace based on its ownership, but other (orthogonal) policies based on its environment (for example, staging vs. prod) or criticality (for example, batch vs. realtime).

**Inferred.** Keeping core Kubernetes namespaces flat avoided baking one organizational tree into every API URL path and controller watch, pushing grouping onto arbitrary labels or optional controllers.

**No stated rationale found.** The original `architecture/namespaces.md` design proposal contains no section explicitly arguing against nested namespaces (searched the full file for "nest", "hierarch", "flat", "tree": 0 matches).

**Constraints.** REST API paths (`/api/v1/namespaces/{namespace}/{resource}`), cluster-wide unique namespace names, and distributed controllers watching namespace-scoped objects.

**Costs and dissent.** HNC itself was archived in 2025. `enj` (GitHub `MEMBER`, approving on behalf of `@kubernetes/sig-auth-leads` in the issue) recorded the decision in `kubernetes/org#5484`:

Source: https://github.com/kubernetes/org/issues/5484

> Per the Feb 26, 2025 SIG Auth meeting ([agenda](https://docs.google.com/document/d/1woLGRoONE3EBVx-wTb4pvp4CI7tmLZ6lS26VTbosLKM/edit?tab=t.0#heading=h.nw7k06vvcj1), [recording](https://youtu.be/h0bSpRBe_Lg?t=583)), we made the decision to archive the hierarchical-namespaces project due to a lack of maintainers and adopters.

**Producer identity.** Separate. A namespace scopes objects; workload identity is carried by `Pod`/`ServiceAccount`/labels inside the namespace.

**Whole design.** Has none of (a), (b) or (c) as a data-write pipeline.

---

### A3. Apache Pulsar (fixed levels, with a level later removed)

**What it does.** Read on 2026-12-05 (UTC) at Apache Pulsar `v5.0.1` (`pip/pip-10.md`, `pip/pip-11.md`). A Pulsar topic address is a positional URI of fixed depth: `persistent://<tenant>/<namespace>/<topic>`. Historically (pre-2.0), it had four path levels: `<property>/<cluster>/<namespace>/<topic>`, where "property" was later standardized to "tenant" and PIP-10 removed the `<cluster>` level. PIP-11 added short topic names (`my-topic` expanding to `public/default/my-topic`). Operators provision tenants and namespaces; applications address topics by name.

**Stated why.** Matteo Merli (`merlimat`, PIP-10's named author) explained in PIP-10 why embedding the physical `cluster` level in the ordered path caused concrete operational failures and a misleading hierarchy:

Source: https://github.com/apache/pulsar/blob/v5.0.1/pip/pip-10.md

> Currently in Pulsar there is a distinction between *local* and *global* topics, where *global* topics are replicated and *local* topics are not. A topic is *global* if it's created on a *global* namespace and *local* if it's created on a namespace that it's tied to a particular Pulsar cluster.

> * If a user starts with *local* topic in a single cluster, later this cannot be converted into a *global* topic directly, because the topic name already include the particular cluster

> * Looking at the topic or namespace name, there is the wrong impression of a hierarchy between a tenant and a cluster, while in reality there is a many to many relationship between the two.

Matteo Merli and Sijie Guo (`sijie`) explained in PIP-11 why `tenant` and `namespace` exist and why short default names were still needed:

Source: https://github.com/apache/pulsar/blob/v5.0.1/pip/pip-11.md

> Pulsar was designed as a multi-tenant system from the very beginning. From this it originate the notions of tenants and namespaces to allow users to administrate and operate their own topics. In Pulsar, all these concepts are explicitly set in the namespace and topic names.

**Inferred.** Embedding a deployment attribute (`cluster`) as a mandatory positional level of an identifier prevented changing that attribute without renaming every topic and breaking producers and consumers.

**No stated rationale found.** None missing for PIP-10 and PIP-11; the separate rename of "property" to "tenant" was not traced to its individual commit or mailing-list thread.

**Constraints.** Long-lived distributed pub/sub broker where producers and consumers hard-code topic URIs; backward compatibility required supporting both old four-part and new three-part topic names during migration.

**Costs and dissent.** Removing one level (`cluster`) required a major release (Pulsar 2.0.0) and dual-format compatibility.

**Producer identity.** Separate. A producer registers its own `producerName` and client metadata on the broker connection, independent of the `tenant/namespace/topic` path.

**Whole design.** Has (a) a fixed-depth positional path in the topic address (not bound on a write handle with per-write override), and neither (b) optional column materialization nor (c) Hive-style object-storage paths.

---

### A4. Azure Cosmos DB hierarchical partition keys (subpartitioning)

**What it does.** Read on 2026-12-05 (UTC) from Microsoft Learn (`hierarchical-partition-keys`, `partitioning-overview`, and `troubleshoot-bad-request`, live vendor docs) and `Azure/azure-cosmos-dotnet-v3` at commit `a2d8bbfa` (`PartitionKeyBuilder.cs`, `ContainerCore.Items.cs`). A container's partition key may be a single property path or a **hierarchical partition key** (also called **subpartitioning**) of up to **three ordered levels** (for example `/tenantId`, `/userId`, `/sessionId`), defined by the operator/developer at container creation. Every document carries those properties; SDK point operations supply the full ordered tuple of values (the .NET SDK encodes a level an item lacks as `Undefined`; service-side acceptance across operations and SDKs is **Unverified**), and queries may filter on any leading prefix. A supplied partition key value that disagrees with the document's body property returns HTTP 400 (shown for a single-path key in `troubleshoot-bad-request`).

Source: https://learn.microsoft.com/en-us/azure/cosmos-db/troubleshoot-bad-request

> A response with this error means you're executing an operation and passing a partition key value that doesn't match the document's body value for the expected property.

**Stated why.** Microsoft's official documentation states the scaling and query-routing reasons:

Source: https://learn.microsoft.com/en-us/azure/cosmos-db/hierarchical-partition-keys

> By using hierarchical partition keys (also called subpartitoning), you can configure up to a three-level hierarchy for your partition keys to further optimize data distribution and for a higher level of scaling. If you use synthetic keys today, have scenarios in which partition keys can exceed 20 GB of data, or would like to ensure that each tenant's document maps to its own logical partition, subpartitioning can help. If you use this feature, logical partition key prefixes can exceed 20 GB and 10,000 request units per second (RU/s). Queries by prefix are efficiently routed to the subset of partitions that hold the data.

The same page gives explicit guidance on cardinality across every level:

Source: https://learn.microsoft.com/en-us/azure/cosmos-db/hierarchical-partition-keys

> For all containers, each level of the full path (starting with the first level) of your hierarchical partition key should: Have a high cardinality.

**Inferred.** Ordering matters because Cosmos DB hashes the path prefix-by-prefix so a query specifying `/tenantId` alone (or `/tenantId` + `/userId`) routes only to the physical partitions holding that prefix, whereas omitting `/tenantId` forces a cross-partition fan-out.

**No stated rationale found.** No stated reason was found on the fetched pages for why the maximum depth is capped specifically at three levels.

**Constraints.** Distributed NoSQL document database with a hard 20 GB logical partition size limit and a 10,000 RU/s physical partition throughput ceiling; partition key paths are immutable once a container is created; a physical partition splits at 50 GB, so one first-level value may span several physical partitions:

Source: https://learn.microsoft.com/en-us/azure/cosmos-db/hierarchical-partition-keys

> When a physical partition exceeds 50 GB of storage, Azure Cosmos DB automatically splits the physical partition so that roughly half of the data is on one physical partition, and half is on the other.

**Costs and dissent.** Microsoft documents immutability and permission limitations:

Source: https://learn.microsoft.com/en-us/azure/cosmos-db/hierarchical-partition-keys

> You can specify hierarchical partition keys only up to three layers in depth. Hierarchical partition keys can currently be enabled only on new containers. You must set partition key paths at the time of container creation, and you can't change them later. To use hierarchical partitions on existing containers, create a new container with the hierarchical partition keys set and move the data by using container copy jobs.

> You can't assign a permission to a partial prefix of the hierarchical partition key path. Permissions can only be assigned to the entire logical partition key path.

**Producer identity.** Separate (not part of the partition key unless an application chooses a property for it).

**Whole design.** Has (a) an ordered multi-level key (up to 3 levels, fixed per container) and (b) its levels are document properties themselves (not optional extra columns); does not have (c) Hive-style object-storage paths.

---

### A5. FoundationDB tuple layer, subspaces and directory layer

**What it does.** Read on 2026-12-05 (UTC) at FoundationDB `7.4.8` (`developer-guide.rst` and `data-modeling.rst`). FoundationDB's underlying store is a flat ordered key-value space of byte strings. On top of it, the **tuple layer** encodes ordered, typed tuples into order-preserving byte prefixes; a **subspace** holds a byte prefix prepended to all keys inside it; and the **directory layer** maps a hierarchical path (a tuple of strings, arbitrary depth, application-named) to a short, independently allocated subspace prefix.

**Stated why.** FoundationDB's developer guide states why the directory layer interposes an indirection between logical hierarchical paths and physical key prefixes:

Source: https://github.com/apple/foundationdb/blob/7.4.8/documentation/sphinx/source/developer-guide.rst

> Directories are identified by hierarchical paths analogous to the paths in a Unix-like file system. A path is represented as a tuple of strings. Each directory has an associated subspace used to store its content. The directory layer maps each path to a short prefix used for the corresponding subspace. In effect, directories provide a level of indirection for access to subspaces.

> The prefixes of ``a``, ``b``, and ``c`` are allocated independently and will usually not increase in length. The indirection from paths to subspaces allows keys to be kept short and makes it fast to move directories (i.e., rename their paths).

**Inferred.** Separating logical hierarchy from physical storage prefix prevents two costs of literal path keys: key-size bloat as depth grows, and rewriting every stored key when a level is renamed or reparented.

**No stated rationale found.** None missing for the directory indirection; no stated limit on logical path depth was found in `developer-guide.rst`.

**Constraints.** Ordered transactional KV store with a shared cluster metadata space and a high-contention prefix allocator; requires coordination with the database to open or create a directory before writing keys into its subspace.

**Costs and dissent.** Because child directory prefixes are allocated independently rather than physically nested, a range scan over a parent's subspace does *not* automatically scan its subdirectories; traversing a subtree requires walking the directory metadata first.

**Producer identity.** Separate (client connection/process metadata, not part of the directory path).

**Whole design.** Has (a) arbitrary-depth ordered string-tuple paths mapped to subspaces; has neither (b) tabular columns nor (c) Hive-style object-storage paths (and explicitly decouples physical prefixes from logical paths).

---

### A6. VictoriaMetrics cluster multitenancy

**What it does.** Read on 2026-12-05 (UTC) at VictoriaMetrics `v1.157.0` (`Cluster-VictoriaMetrics.md`). VictoriaMetrics cluster identifies a tenant by a fixed two-level numeric pair, `accountID` or `accountID:projectID`, where each component is an unsigned 32-bit integer (`[0 .. 2^32)`); omitting `projectID` defaults it to `0`. Tenants may be passed in the request URL path, via HTTP headers `AccountID` and `ProjectID` (enabled by default from `v1.150.0`), or per time series via labels `vm_account_id` and `vm_project_id` on the `/insert/multitenant/` endpoint (or with the header `AccountID: multitenant`), where a missing or invalid label sets its ID to `0`. A tenant given in the URL wins over the headers. The guide says the separate relational database for tenant information is managed by a service in front of the cluster, such as `vmauth` or `vmgateway`, and that a tenant is created automatically when its first data point is written.

**Stated why.** VictoriaMetrics's cluster documentation states where other tenant information is expected to live (it does not state why the identifiers are integers), and why label-based multitenancy was added:

Source: https://github.com/VictoriaMetrics/VictoriaMetrics/blob/v1.157.0/docs/victoriametrics/Cluster-VictoriaMetrics.md

> - Each `accountID` and `projectID` is identified by an arbitrary 32-bit integer in the range `[0 .. 2^32)`.
>   If `projectID` is missing, then it is automatically assigned to `0`. It is expected that other information about tenants
>   such as auth tokens, tenant names, limits, accounting, etc. is stored in a separate relational database.

> Multitenancy via labels allows specifying [tenants](#multitenancy) as labels `vm_account_id` and `vm_project_id` during
> ingestion or querying. This feature allows [ingesting workload with mixed tenants](#multitenant-writes) and [querying
> data from multiple tenants](#multitenant-reads) via the same URL.

Labels are read on the `multitenant` endpoints and by the non-HTTP ingestion protocols (Graphite, InfluxDB line protocol over TCP and UDP, OpenTSDB telnet), after operator relabeling, which may set them. They are removed before storage, and each missing or invalid level is set to `0` on its own (a series with only `vm_account_id="42"` goes to `42:0`):

Source: https://github.com/VictoriaMetrics/VictoriaMetrics/blob/v1.157.0/docs/victoriametrics/Cluster-VictoriaMetrics.md

> If `vm_account_id` or `vm_project_id` labels are missing or invalid, then the corresponding `accountID` and `projectID` are set to 0.

> set via `-relabelConfig` command-line flag, so these labels can be set at this stage.

> The `vm_account_id` and `vm_project_id` labels are also taken into account when ingesting data via non-http-based protocols

**Inferred.** Fixing the tenant key to two 32-bit integers keeps per-series index overhead small (8 bytes) and avoids variable-length string handling in storage hot paths, while pushing human-readable names and hierarchies to an external database.

**No stated rationale found.** `Cluster-VictoriaMetrics.md` does not state why two numeric levels (`accountID` and `projectID`) were chosen instead of one or three.

**Constraints.** High-throughput time-series database where every ingested series is tagged internally with its tenant pair; cross-tenant writes over a single connection required the later `vm_account_id`/`vm_project_id` label mechanism.

**Costs and dissent.** Operators who want human-readable or deeper organizational hierarchies must maintain a separate external mapping database from organizational names to `(accountID, projectID)` pairs.

**Producer identity.** Separate. Tenant is `(accountID, projectID)`; producer/target identity is carried in Prometheus-style metric labels (`job`, `instance`, etc.).

**Whole design.** Has a fixed two-level numeric key (or, on separate `multitenant` endpoints and non-HTTP protocols, a per-series tenant from `vm_account_id`/`vm_project_id` labels, each level `0` when its label is missing or invalid, unless operator relabeling sets it); does not materialize arbitrary user-named levels into Hive-style object-storage paths.

---

### A7. OpenStack Keystone hierarchical multitenancy

**What it does.** Read on 2026-12-05 (UTC) from `openstack/keystone-specs` at commit `2cc6c7c8` (`specs/keystone/juno/hierarchical_multitenancy.rst` and `specs/keystone/kilo/project-hierarchy-retrieval.rst`). Keystone nests **projects** (formerly "tenants") in trees under a **domain**, so a project has a `parent_id` pointing to another project or its domain. Depth is bounded by configuration rather than fixed to one level; operators or delegated project admins name levels.

**Stated why.** The Juno specification states the organizational and quota-delegation problem:

Source: https://github.com/openstack/keystone-specs/blob/2cc6c7c8a59a303098aaccaa776352c13b79d1d3/specs/keystone/juno/hierarchical_multitenancy.rst

> This enables the management of projects and quotas in a way that is more comfortable for private clouds, because in a private cloud, you can organize better your departmental divisions they work as "subprojects". In short, the proposal is to modify the organizational structure of OpenStack, creating nested projects in Keystone.

**Inferred.** Allowing arbitrary subproject trees mirrored enterprise org charts for delegated IAM and quota distribution across divisions and teams.

**No stated rationale found.** No single post-mortem on later quota-management complexity was fetched from OpenStack Nova/Cinder mailing lists (see "Candidates not examined").

**Constraints.** Identity and RBAC control plane with a relational backend; a token is scoped to the target project on which an action is performed, and an inheritable role assignment reaches child projects:

Source: https://github.com/openstack/keystone-specs/blob/2cc6c7c8a59a303098aaccaa776352c13b79d1d3/specs/keystone/juno/hierarchical_multitenancy.rst

> * Token must be scoped to the target project on which the action is
>   performed.

**Costs and dissent.** The Juno spec proposed an unnamed configuration option bounding the tree's depth, defaulting to 5, and in its first release fixed each project's parent:

Source: https://github.com/openstack/keystone-specs/blob/2cc6c7c8a59a303098aaccaa776352c13b79d1d3/specs/keystone/juno/hierarchical_multitenancy.rst

> * As of the first release we should have a configuration option allowing to
>   restrict the depth of the tree with a reasonable default of 5.

> * In this first release, It will not be possible to update the hierarchy.
>   So we can't change the parent project of any project.

The cost of nested quotas across other OpenStack services is not recorded here (see "Candidates not examined").

**Producer identity.** Separate (service users / tokens are independent of project hierarchy).

**Whole design.** Control-plane IAM hierarchy only; has none of (b) or (c).

---

### A8. Apache Iceberg namespaces, Graphite vs Prometheus, Kafka KIP-37, and brief Group A comparables

In this section and in B9 and C9, a field an entry does not name was not examined for it, and nothing later in this file rests on that field (see "Candidates not examined, or dropped").

- **Apache Iceberg namespaces** (read 2026-12-05 UTC at `apache-iceberg-1.12.0`, `Namespace.java` and `open-api/rest-catalog-open-api.yaml`; also noted in `research/21-what-makes-a-declaration-valid.md` L1562, re-fetched here). An Iceberg `Namespace` is an ordered array of zero or more string levels (`Namespace.of(String... levels)`), operator-named, with allowed depth determined by the catalog implementation. In the REST catalog OpenAPI spec, multipart namespaces in URL paths default to the ASCII unit separator `0x1F` (`%1F`), later made configurable via `/config` `namespace-separator`:

  Source: https://github.com/apache/iceberg/blob/apache-iceberg-1.12.0/open-api/rest-catalog-open-api.yaml

  > If parent is a multipart namespace, the parts must be separated by the namespace separator as
  > indicated via the /config override `namespace-separator`, which defaults to the unit separator `0x1F` byte (url encoded `%1F`).
  > To be compatible with older clients, servers must use both the advertised separator and `0x1F` as valid separators when decoding namespaces.

  *Costs and dissent:* the separator was made configurable because `%1F` is a control character that the Servlet specification may reject, as the pull request that changed the specification states (`nastra`, GitHub `CONTRIBUTOR` as fetched); servers must still accept `0x1F` from older clients (`rest-catalog-open-api.yaml`, above). *Producer identity:* separate. *Whole design:* catalog namespace only; does not materialize into row columns or Hive partition paths.

  Source: https://github.com/apache/iceberg/pull/14448

  > This causes [issues](https://github.com/apache/iceberg/issues/10338), since it's a [control character](https://www.compart.com/en/unicode/category/Cc) and the [Servlet spec](https://jakarta.ee/specifications/servlet/6.0/jakarta-servlet-spec-6.0.html#uri-path-canonicalization) can reject such characters.
- **Unity Catalog (brief)** (read 2026-12-05 UTC at `unitycatalog/unitycatalog` `v0.7.0`, `docs/index.md`): fixes a three-level namespace (`catalog.schema.table`) across tables, files, functions and AI models, compatible with Hive Metastore and Iceberg REST APIs; no stated rationale for fixing three levels rather than arbitrary depth was found in `docs/index.md`.
- **Graphite dotted paths vs Prometheus label sets** (read 2026-12-05 UTC at `graphite-project/graphite-web` `1.1.10` `docs/tags.rst` and `prometheus/docs` commit `9124693` `docs/concepts/data_model.md`). Graphite historically encoded every metric dimension as positional dot-separated segments (`a.b.c`). In Graphite 1.1.x, the authors added unordered key-value tags:

  Source: https://github.com/graphite-project/graphite-web/blob/1.1.10/docs/tags.rst

  > From the release of the 1.1.x series, Graphite supports storing data using tags to identify each series. This allows for much more flexibility than the traditional hierarchical layout. When using tag support, each series is uniquely identified by its name and set of tag/value pairs.

  By contrast, Prometheus's data model identifies every time series by a metric name and an unordered set of key-value labels, where an empty label value equals an absent label:

  Source: https://github.com/prometheus/docs/blob/9124693ff7c4fbd447c53af355dfd7c224a8f7c0/docs/concepts/data_model.md

  > Labels with an empty label value are considered equivalent to labels that do not exist.

  *Producer identity:* in Graphite, host/service segments were traditionally baked into the dotted path; in Prometheus, target identity (`job`, `instance`) shares the flat label set with user labels (see B6).
- **Apache Kafka KIP-37 (flat topics)** (read 2026-12-05 UTC from Apache cwiki `KIP-37 - Add Namespaces to Kafka` and JIRA `KAFKA-2630`). Kafka topics remain a flat namespace. KIP-37 proposed SQL-database-like namespaces to group topics for multi-tenancy, default configs and ACLs:

  Source: https://cwiki.apache.org/confluence/display/KAFKA/KIP-37+-+Add+Namespaces+to+Kafka

  > Namespaces will allow/ enable many functionalities that require logical grouping of topics. If you think topic as a SQL table, then namespace is a SQL database that lets you group tables together.

  KIP-37 proposed multi-tiered namespaces that map to storage directories:

  Source: https://cwiki.apache.org/confluence/display/KAFKA/KIP-37+-+Add+Namespaces+to+Kafka

  > The ":" in namespaces will be used to separate tiers. For instance, a namespace "org:apache:kafka" will translate to "org/apache/kafka" in storage layouts.

  In the `dev@kafka.apache.org` thread, Jay Kreps (role not checked against a project file) proposed directories nested to any depth, and later that the on-disk layout not follow them:

  Source: https://lists.apache.org/api/email.lua?id=09q4yrl6mgp9042t9n82zyvys3xzoc8n

  > In this approach we get rid of topics entirely, instead we really just have
  > partitions which are the equivalent of a file and retain their numeric
  > names, and the existing topic concept is just the first directory level but
  > we generalize to allow arbitrarily many more levels of nesting.

  Source: https://lists.apache.org/api/email.lua?id=0hortolmcwp4c7opb85l6nt6p52grvz7

  > 4. I actually don't think the physical layout on disk should be at all
  > connected to the logical directory hierarchy we present.

  The KIP meeting of 2015-10-20 left questions open, and the proposer later reported the discussion stalled:

  Source: https://lists.apache.org/api/email.lua?id=y5pv35dygkfn26z4o33lfbv1zj1108z7

  > * KIP-37: There are questions on how ACL, configurations, etc will work,
  > and whether we should support "move" or not.

  Source: https://lists.apache.org/api/email.lua?id=rlsrg6g2mc42fhk5mgbf96k4075ncj7f

  > the discussion on this has dwindled down for some time, but we will be
  > actively working on this in coming weeks.

  KIP-37 remains `"Under Discussion"`, and `KAFKA-2630` (https://issues.apache.org/jira/browse/KAFKA-2630) is `Open` with no resolution. *No stated rationale found* for Kafka not adopting namespaces or nesting: looked in KIP-37, `KAFKA-2630`, `KAFKA-1575`, 13 messages of the `[DISCUSS] KIP-37` thread and the meeting notes above. **Unverified:** that multi-tenant Kafka clusters commonly rely on topic-name prefixes and prefix ACLs. *Constraints, costs, producer identity:* not examined. *Whole design:* as proposed, operator-created tiers in a topic's name (not set on a write) mapped to storage directories without `key=` names; not adopted.
- **Cloud resource hierarchies (brief)** (read 2026-12-05 UTC): Google Cloud organizes resources as `Organization -> Folders (optional, nested) -> Projects -> Resources` (`cloud.google.com/resource-manager/docs/cloud-platform-resource-hierarchy`); Azure uses `Management groups (nested) -> Subscriptions -> Resource groups -> Resources` (`learn.microsoft.com/en-us/azure/cloud-adoption-framework/ready/azure-setup-guide/organize-resources`); AWS Organizations uses `Root -> Organizational Units (nested) -> Accounts` (`docs.aws.amazon.com/organizations/latest/userguide/orgs_getting-started_concepts.html`). All three are control-plane ownership/policy hierarchies, not per-row data keys.
- **Honeycomb (brief)** (read 2026-12-05 UTC from `changelog.honeycomb.io/preview-new-environments-and-services-functionality-in-honeycomb%21-227356` (published 2022-03-29) and `docs.honeycomb.io/security-compliance/security-data-protection`; `docs.honeycomb.io/get-started/configure/environments/` redirects to the "Configure Honeycomb" landing page, and `docs.honeycomb.io/concepts/environments/` failed to fetch): names a team, environments and datasets, where a team owner manages API keys per environment, environments group related datasets, API keys are scoped to a specific environment, and events sent with a disabled or invalid API key are rejected by Honeycomb's API server. *Stated why* (vendor's 2022 preview announcement): to ease structuring/segmenting data and querying across an environment or within one service:

  Source: https://changelog.honeycomb.io/preview-new-environments-and-services-functionality-in-honeycomb%21-227356

  > Worry less about how to structure and segment your data, and easily query across entire environments or within a specific service.

  > Environments represent instances of your distributed systems or groups of related datasets in Honeycomb.

  > API Keys are scoped to a specific environment.

  Source: https://docs.honeycomb.io/security-compliance/security-data-protection

  > If you send data using a disabled or invalid API Key, our API server will reject your events.

  (Sentry's client scopes are covered in B9.)

---

## Group B: levels reaching fields or columns, and context bound in a client

### B1. Apache Hive partition columns (and full partition-spec check)

**What it does.** Read on 2026-12-04 and 2026-12-05 (UTC) at Apache Hive `rel/release-4.2.1` (`ErrorMsg.java`, `Table.java`, `BaseSemanticAnalyzer.java`, `CreateTableAnalyzer.java`) and `apache/hive-site` commit `3604c2e` (`languagemanual-ddl.md`, `languagemanual-dml.md`, `dynamicpartitions.md`). Research 02 read Hive's partition-spec rules only in part; here the full validation path at `rel/release-4.2.1` was read.

1. **Columns vs partition columns.** Partition columns are declared in `PARTITIONED BY (...)` separately from regular data columns, are *not* stored inside the data files; each partition's values are recorded in the metastore, and by default its directory is named from them (`col1=val1/col2=val2/`). Repeating a data column name in `PARTITIONED BY` is rejected at DDL analysis with `ErrorMsg.COLUMN_REPEATED_IN_PARTITIONING_COLS`:

   Source: https://github.com/apache/hive/blob/rel/release-4.2.1/common/src/java/org/apache/hadoop/hive/ql/ErrorMsg.java

   > COLUMN_REPEATED_IN_PARTITIONING_COLS(10035, "Column repeated in partitioning columns"),

2. **Partition spec on a non-partitioned table, or missing/wrong spec on a partitioned table.** In `Table.validatePartColumnNames` (`Table.java`), if the table has no partition columns and any partition spec is given, Hive throws `ValidationFailureSemanticException`; if the table *is* partitioned and `shouldBeFull` holds with no spec, it throws; if the spec names a column that is not a partition column, it throws `ValidationFailureSemanticException` ("contains non-partition columns"; `ErrorMsg.NONEXISTPARTCOL` is defined but not thrown there); and in `BaseSemanticAnalyzer.java`, a dynamic-partition insert that gives a partition specification must name every table partition column in it and, in `strict` mode (default), at least one static partition column; when an insert into a partitioned table gives no specification, `TableSpec` generates one from the table's partition columns, all dynamic ("if user hasn't specified partition spec generate it from table's partition spec"; since Hive 3.0.0, `languagemanual-dml.md`), and the strict-mode check quoted below sits only in the branch where a specification is given:

   Source: https://github.com/apache/hive/blob/rel/release-4.2.1/ql/src/java/org/apache/hadoop/hive/ql/metadata/Table.java

   > if (CollectionUtils.isEmpty(partCols)) {
   >   if (spec != null) {
   >     throw new ValidationFailureSemanticException(tableName + " table is not partitioned but partition spec exists: " + spec);
   >   }
   >   return;
   > } else if (spec == null) {
   >   if (shouldBeFull) {
   >     throw new ValidationFailureSemanticException(tableName + " table is partitioned but partition spec is not specified");
   >   }
   >   return;
   > }

   Source: https://github.com/apache/hive/blob/rel/release-4.2.1/ql/src/java/org/apache/hadoop/hive/ql/parse/BaseSemanticAnalyzer.java

   > if (numStaPart == 0 && conf.getVar(HiveConf.ConfVars.DYNAMIC_PARTITIONING_MODE).equalsIgnoreCase("strict")) {
   >   throw new SemanticException(ErrorMsg.DYNAMIC_PARTITION_STRICT_MODE.getMsg());
   > }

**Stated why.** The Hive dynamic partitions design document states why partition column order is fixed and why a dynamic partition column may not precede a static one:

Source: https://github.com/apache/hive-site/blob/3604c2eeb4ba505f2599e7741e5164a3ad7aa3b3/content/Development/designdocs/dynamicpartitions.md

> If there are multiple partitioning columns, their order is significant since that translates to the directory structure in HDFS: partitioned by (ds string, dept int) implies a directory structure of ds=2009-02-26/dept=2.

**Inferred.** Disallowing overlap between data columns and partition columns prevents ambiguity between the value encoded in the directory path and a potentially conflicting value stored inside a file, and avoids duplicating constant partition values on every row.

**No stated rationale found.** No explicit prose rationale was found in `ErrorMsg.java` or `languagemanual-ddl.md` beyond the error message for `COLUMN_REPEATED_IN_PARTITIONING_COLS`.

**Constraints.** SQL DDL/DML evaluated at compile time against a central Hive Metastore, which holds each table's partitions; by default a partition's directory is named from its values, but a partition may be given its own `LOCATION`, and directories changed outside Hive are not seen until partitions are added, dropped or repaired:

Source: https://github.com/apache/hive-site/blob/3604c2eeb4ba505f2599e7741e5164a3ad7aa3b3/content/docs/latest/language/languagemanual-ddl.md

> Hive stores a list of partitions for each table in its metastore. If, however, new partitions are directly added to HDFS (say by using `hadoop fs -put` command) or removed from HDFS, the metastore (and hence Hive) will not be aware of these changes to partition information unless the user runs `ALTER TABLE table_name ADD/DROP PARTITION` commands on each of the newly added or removed partitions, respectively.

**Costs and dissent.** See C1 for Hive's four storage-path costs (cardinality, small files, renaming/reordering, scheme changes).

**Producer identity.** None built in.

**Whole design.** Has ordered partition columns that appear as table columns on read and map directly to Hive-style paths (b and c), declared as table columns in DDL rather than a scope key set by a producer apart from the table's columns (not a).

---

### B2. Apache Spark partition discovery and overlapping columns

**What it does.** Read on 2026-12-04 and 2026-12-05 (UTC) at Apache Spark `v4.3.0` (`docs/sql-data-sources-parquet.md`, `HadoopFsRelation.scala`, `PartitioningUtils.scala`) and JIRA `SPARK-18108` with its pull request `apache/spark#16030`. Spark automatically discovers `key=value` directory levels under `basePath` and exposes them as columns, inferring numeric/date/timestamp types by default (`spark.sql.sources.partitionColumnTypeInference.enabled`, default `true`; when `false`, all partition columns become strings).

Source: https://github.com/apache/spark/blob/v4.3.0/docs/sql-data-sources-parquet.md

> can be configured by `spark.sql.sources.partitionColumnTypeInference.enabled`, which is default to `true`. When type inference is disabled, string type will be used for the partitioning columns. Starting from Spark 1.6.0, partition discovery only finds partitions under the given paths by default.

When a discovered partition column shares a name with a column inside the Parquet/data files, `HadoopFsRelation` merges the two schemas rather than failing on read:

Source: https://github.com/apache/spark/blob/v4.3.0/sql/core/src/main/scala/org/apache/spark/sql/execution/datasources/HadoopFsRelation.scala

> // When data and partition schemas have overlapping columns, the output
> // schema respects the order of the data schema for the overlapping columns, and it
> // respects the data types of the partition schema.

**Stated why.** The pull request that introduced the merge precedence (`maropu`, GitHub `MEMBER`, fixing `SPARK-18108`) states the bug it fixed: the logical and physical layers assumed different types for a partition column that also appears in the files:

Source: https://github.com/apache/spark/pull/16030

> The root cause is that a logical layer (`HadoopFsRelation`) and a physical layer (`VectorizedParquetRecordReader`) have a different assumption on partition schema; the logical layer trusts the data schema to infer the type the overlapped partition columns, and, on the other hand, the physical layer trusts partition schema which is inferred from path string. To fix this bug, this pr simply updates `HadoopFsRelation.schema` to respect the partition columns position in data schema and respect the partition columns type in partition schema.

On writes (`df.write.partitionBy(...)`), Spark's `InsertIntoHadoopFsRelationCommand` separates partition columns from data columns when writing files. Why `partitionBy()` is refused with `insertInto()` is a different question; research 02 quotes and links `apache/spark#13747` on it, and it was not fetched again here.

**Inferred.** Allowing overlapping columns on read accommodates external datasets written by tools that kept partition columns inside their Parquet files. On write, `InsertIntoHadoopFsRelationCommand.run` (`v4.3.0`, read in survey B) checks the output column names for duplicates unless the file format allows them; why was not traced.

**No stated rationale found.** For keeping the data schema's column position, beyond the fix above: none in `HadoopFsRelation.scala`, `sql-data-sources-parquet.md` or `apache/spark#16030`.

**Constraints.** Distributed batch query engine reading heterogeneous object-storage directories where files may have been produced outside Spark.

**Costs and dissent.** Automatic type inference on partition directory names can mis-type string identifiers that happen to look numeric (for example leading-zero IDs), which is why `partitionColumnTypeInference.enabled = false` exists.

**Producer identity.** None built in.

**Whole design.** Storage reader/writer for (b) and (c); partition levels are table columns, not a scope key set by a producer apart from them (not a).

---

### B3. Apache Arrow Dataset partitioning

**What it does.** Read on 2026-12-04 and 2026-12-05 (UTC) at Apache Arrow `apache-arrow-26.0.1` (`cpp/src/arrow/dataset/partition.h`, `docs/source/python/dataset.rst`). Arrow Dataset defines two primary directory-based partitionings, illustrating the contrast between positional paths and named key-value maps:

- `DirectoryPartitioning`: levels are **positional** (`/2009/11`), and the **reader** supplies the schema naming and typing each segment in order.
- `HivePartitioning`: levels are **named in the path** (`/day=321/ignored=3.4/year=2009`), and field order in the path is ignored on read.

Source: https://github.com/apache/arrow/blob/apache-arrow-26.0.1/cpp/src/arrow/dataset/partition.h

> /// \brief DirectoryPartitioning parses one segment of a path for each field in its
> /// schema. All fields are required, so paths passed to DirectoryPartitioning::Parse
> /// must contain segments for each field.
> ///
> /// For example given schema<year:int16, month:int8> the path "/2009/11" would be
> /// parsed to ("year"_ == 2009 and "month"_ == 11)

> Partition keys are represented in
> /// the form $key=$value in directory names.
> /// Field order is ignored, as are missing or unrecognized field names.
> ///
> /// For example given schema<year:int16, month:int8, day:int8> the path
> /// "/day=321/ignored=3.4/year=2009" parses to ("year"_ == 2009 and "day"_ == 321)

**No stated rationale found.** The header comments in `partition.h` (above) specify the parsing contracts for positional (`DirectoryPartitioning`) and self-describing (`HivePartitioning`) paths and state no reason for offering both. No explicit design rationale was found in `partition.h` or `dataset.rst` for how a partition field colliding with an in-file column is resolved; `discovery.cc` / `scanner.cc` were read without finding a prose statement of policy.

**Inferred.** The positional mode (`DirectoryPartitioning`) lets datasets written without Hive `key=` prefixes still project path segments as columns when a schema is provided, saving path bytes at the cost of requiring every reader to know the exact ordered schema and disallowing omitted intermediate levels; `HivePartitioning` is self-describing and tolerates reordered or extra levels, at the cost of repeating `key=` in every path.

**Constraints.** In-process C++/Python columnar dataset library reading and writing Parquet/IPC/CSV files across local and object filesystems.

**Costs and dissent.** Positional `DirectoryPartitioning` breaks if a level is omitted or reordered because all fields in its schema are required in exact order.

**Producer identity.** None built in.

**Whole design.** File/dataset library covering (b) and (c), with both positional and named-key path modes; partition fields are fields of the dataset's schema, not a scope key set by a producer apart from them (not a).

---

### B4. DuckDB Hive partitioning and `PARTITION_BY`

**What it does.** Read on 2026-12-04 and 2026-12-05 (UTC) at DuckDB `v2.0.1` (`src/planner/binder/statement/bind_copy.cpp`), `duckdb/duckdb-web` commit `abe8ff7` (`docs/2.0/data/partitioning/hive_partitioning.md`, `partitioned_writes.md`), and `duckdb/duckdb#12886`. On read, `hive_partitioning = true` materializes `key=value` directory segments as columns (optional: `hive_partitioning = false` omits them). On write, `COPY ... (PARTITION_BY (year, month))` writes Hive-style directories in the declared column order and by default **does not write partition columns into the Parquet/CSV files** (`write_partition_columns` defaults to `false` in `bind_copy.cpp`). Setting `WRITE_PARTITION_COLUMNS true` writes them into the files as well. DuckDB 2.0 also added `PARTITION_PATH` for custom subdirectory layouts.

Source: https://github.com/duckdb/duckdb-web/blob/abe8ff78d5d4f9f26c48188f4ad0c62dec08b569/docs/2.0/data/partitioning/hive_partitioning.md

> When reading, the partition columns are read from the directory structure and can be included or excluded depending on the `hive_partitioning` parameter.

Source: https://github.com/duckdb/duckdb/blob/v2.0.1/src/planner/binder/statement/bind_copy.cpp

> static void ValidateCopyToOutputColumns(const CopyToResolvedOptions &options, idx_t column_count) {
> 	if (!options.write_partition_columns && options.partition_cols.size() == column_count) {
> 		throw NotImplementedException("No column to write as all columns are specified as partition columns. "
> 		                              "WRITE_PARTITION_COLUMNS option can be used to write partition columns.");
> 	}
> }

**Stated why.** In `duckdb/duckdb#12886`, the PR author (`ykskb`, GitHub `CONTRIBUTOR`) motivated skipping partition columns from output files to fix duplicate-column errors when reading partitioned writes back with Hive partitioning enabled, and `Mytherin` (GitHub `MEMBER`) pushed the option into the generic `COPY TO` operator rather than only Parquet:

Source: https://github.com/duckdb/duckdb/pull/12886

> Fixes the issue of duplicate columns created for partitioned writes of Parquet files which is mentioned in https://github.com/duckdb/duckdb/issues/12147 and https://github.com/duckdb/duckdb/discussions/11931

> I don't think the Parquet writer is the correct place to fix this. Fixing this only in the Parquet writer means the issue will persist when writing partitioned CSV files or JSON files. Ideally this is fixed generically within the copy to function.

In a review comment on the same pull request, `Mytherin` asked for partition columns to be left out of files by default, citing other systems without naming them, and the PR author then made that the default and added `WRITE_PARTITION_COLUMNS`:

Source: https://github.com/duckdb/duckdb/pull/12886

> I would invert this behavior and do this by default given that that's the behavior other systems have (i.e. change this option to `WRITE_PARTITION_COLUMNS` instead).

On write costs, DuckDB's documentation warns:

Source: https://github.com/duckdb/duckdb-web/blob/abe8ff78d5d4f9f26c48188f4ad0c62dec08b569/docs/2.0/data/partitioning/partitioned_writes.md

> Note that it can be very expensive to write a larger number of partitions as many files will be created. The ideal partition count depends on how large your dataset is.

**Inferred.** Leaving partition columns out of files by default also avoids repeating constant partition values inside every row.

**No stated rationale found.** No prose documentation was found in `hive_partitioning.md` stating the precedence rule if a Parquet file *does* contain a column of the same name as a Hive directory key during a read with `hive_partitioning = true` (not traced further through `multi_file_column_mapper.cpp`).

**Constraints.** Embedded analytical SQL engine; `COPY ... PARTITION_BY` writes one file per thread per partition directory unless configured otherwise.

**Costs and dissent.** Writing many partitions creates many open files and small files (`partitioned_writes.md`, above); DuckDB's documentation advises percent-encoding with `url_encode` for slashes in column *names*, while the default Hive layout builds each component with `hive_partition_component`, which "returns a URL-encoded `name=value` component" (`partitioned_writes.md`; `CreateHivePartitionPath` in `physical_copy_to_file.cpp`); the rest of the write path was not traced.

**Producer identity.** None built in.

**Whole design.** Covers (b) and (c) as a SQL engine; `PARTITION_BY` names table columns, not a scope key set by a producer apart from them (not a).

---

### B5. Elastic data streams and `data_stream.*` fields

**What it does.** Read on 2026-12-05 (UTC) at Elastic Common Schema `elastic/ecs` `v9.5.0` (`schemas/data_stream.yml`) and Elasticsearch `v9.5.7` (`docs/reference/ingest-processor/reroute-processor.md`, `docs/reference/elasticsearch/mapping-reference/keyword.md`). Elastic's data stream naming scheme fixes three ordered parts joined by hyphens: `{data_stream.type}-{data_stream.dataset}-{data_stream.namespace}` (for example `logs-nginx.access-production`). The same three parts are mapped as `constant_keyword` fields `data_stream.type`, `data_stream.dataset` and `data_stream.namespace`, whose value is fixed per backing index: a document may omit them or carry the same value, and a different value is disallowed (`keyword.md`). An ingest `reroute` processor can dynamically route a document to a target data stream using its `data_stream.dataset` and `data_stream.namespace` fields, and sets all three on the documents it reroutes.

Source: https://github.com/elastic/elasticsearch/blob/v9.5.7/docs/reference/elasticsearch/mapping-reference/keyword.md

> It is both allowed to submit documents that don’t have a value for the field or that have a value equal to the value configured in mappings.

> However providing a value that is different from the one configured in the mapping is disallowed.

Source: https://github.com/elastic/ecs/blob/v9.5.0/schemas/data_stream.yml

> The data_stream fields take part in defining the new data stream naming scheme. In the new data stream naming scheme the value of the data stream fields combine to the name of the actual data stream in the following manner: `{data_stream.type}-{data_stream.dataset}-{data_stream.namespace}`. This means the fields can only contain characters that are valid as part of names of data streams.

Source: https://github.com/elastic/elasticsearch/blob/v9.5.7/docs/reference/ingest-processor/reroute-processor.md

> When the `destination` option is not set, the processor operates in data stream mode. This mode requires that your data stream follows the [data stream naming scheme](docs-content://reference/fleet/data-streams.md#data-streams-naming-scheme). Data stream names consist of three parts: `<type>-<dataset>-<namespace>`.

**Stated why.** `data_stream.yml` states that the three fields exist to define and mirror the data stream name; `reroute-processor.md` states the purpose of routing by content/metadata:

Source: https://github.com/elastic/elasticsearch/blob/v9.5.7/docs/reference/ingest-processor/reroute-processor.md

> This allows you to dynamically direct documents to appropriate destinations based on their content or metadata.

**Inferred.** Mapping the three fields as `constant_keyword` lets Elasticsearch store one value per backing index rather than per document while letting queries filter across streams using ordinary field predicates, and keeps stream routing and document fields aligned.

**No stated rationale found.** The rendered Elastic web documentation pages (`www.elastic.co/docs/...`) returned errors/redirects to `curl` (403/near-empty) and were not read; `keyword.md` at `v9.5.7` says a differing value is disallowed, while the exact error text and full character/length constraints were not read (marked under "Candidates not examined").

**Constraints.** Search/observability engine where backing indices are named from the three parts and queried across wildcards (`logs-*-*`).

**Costs and dissent.** ECS states that `type`, `dataset` and `namespace` must not contain `-` (`data_stream.yml`); the reroute processor's documentation states it for `dataset` only, and Elasticsearch `v9.5.7` (`server/src/main/java/org/elasticsearch/cluster/metadata/DataStream.java`) disallows `-` in `type` and `dataset` but not in `namespace`, whose part is read as everything after the second `-` (`modules/ingest-common/src/main/java/org/elasticsearch/ingest/common/RerouteProcessor.java`). **Inferred:** the restriction follows from `-` separating the parts, and a fourth part would break the three-part scheme.

**Producer identity.** Combined in one three-part name: `dataset` "can contain anything that makes sense to signify the source of the data" (**Inferred**: a kind of producer; ECS's `service.*` and `agent.*` fields, which ticket 31 reads as producer identity, were not read here), while `namespace` is "A user defined namespace" for "grouping of data" (example `production`); ECS gives the namespace no tenant or environment meaning of its own (`data_stream.yml`).

**Whole design.** Fixed three-part ordered name that both maps into `constant_keyword` fields (present in a document only if supplied or set by `reroute`, b) and determines backing index names (analogous to c, though Elasticsearch indices rather than Hive object-storage paths); not an arbitrary-depth client handle path (partial a).

---

### B6. Prometheus label collisions (`honor_labels` and `external_labels`)

**What it does.** Read on 2026-12-05 (UTC) at Prometheus `v3.16.0` (`docs/configuration/configuration.md`). Prometheus attaches server-side target labels (`job`, `instance`, and service-discovery/relabel target labels) into the same flat label map as scraped metric labels. On a name clash, `honor_labels: false` (default) renames the scraped label to `exported_<original-label>` and keeps the server-side label; `honor_labels: true` keeps the scraped label and drops the conflicting server-side label. Globally configured `external_labels` (used on remote write and federation) only fill in when the series does *not* already carry that label.

Source: https://github.com/prometheus/prometheus/blob/v3.16.0/docs/configuration/configuration.md

> # If honor_labels is set to "true", label conflicts are resolved by keeping label
> # values from the scraped data and ignoring the conflicting server-side labels.
> #
> # If honor_labels is set to "false", label conflicts are resolved by renaming
> # conflicting labels in the scraped data to "exported_<original-label>" (for
> # example "exported_instance", "exported_job") and then attaching server-side
> # labels.
> #
> # Setting honor_labels to "true" is useful for use cases such as federation and
> # scraping the Pushgateway, where all labels specified in the target should be
> # preserved.
> #
> # Note that any globally configured "external_labels" are unaffected by this
> # setting. In communication with external systems, they are always applied only
> # when a time series does not have a given label yet and are ignored otherwise.

**Stated why.** The configuration documentation states why `honor_labels: true` exists (federation and Pushgateway, where the target proxies labels for other producers) and preserves both values under `honor_labels: false` via `exported_` rather than silently dropping scraped data.

**Inferred.** Because Prometheus has a single flat label namespace with no separate metadata envelope, server-injected identity and user-supplied labels inevitably collide and require an explicit disambiguation policy (`exported_` prefix vs precedence).

**No stated rationale found.** None missing for `honor_labels`; the initial commit introducing `exported_` was not traced.

**Constraints.** Pull-based metrics scraper with a single flat key-value label set per time series.

**Costs and dissent.** Renaming clashing labels to `exported_<name>` surprises queries that expect the original label name, while `honor_labels: true` lets an untrusted target spoof `job` or `instance`.

**Producer identity.** Single flat label map (`job`, `instance` alongside metric labels).

**Whole design.** Flat unordered label map only; none of (a), (b) or (c).

---

### B7. OpenTelemetry Resource, Instrumentation Scope, Baggage and `service.*`

**What it does.** Read on 2026-12-05 (UTC) at OpenTelemetry specification `v1.63.0` (`specification/resource/sdk.md`, `specification/overview.md`, `specification/baggage/api.md`, `specification/common/instrumentation-scope.md`, `specification/compatibility/prometheus_and_openmetrics.md`, `specification/error-handling.md`, `specification/trace/sdk.md`) and semantic conventions `v1.45.0` (`docs/registry/attributes/service.md`). OpenTelemetry keeps **three distinct attribute containers** rather than one flat map:

1. **Resource**: immutable attributes describing the producing entity (for example `service.namespace`, `service.name`, `service.instance.id`), attached once per SDK/provider.
2. **Instrumentation Scope**: attributes describing the logical unit of software emitting telemetry, usually an instrumentation library (`specification/common/instrumentation-scope.md`, carrying `name`, `version`, `schema_url`, scope attributes).
3. **Signal/data-point/log attributes**: per-event key-value pairs.

Separately, **Baggage** propagates application-defined request-scoped name/value pairs across a distributed `Context`. Baggage is an unordered set with unique keys ("Each name in `Baggage` MUST be associated with _exactly one value_").

Source: https://github.com/open-telemetry/opentelemetry-specification/blob/v1.63.0/specification/baggage/api.md

> In OpenTelemetry `Baggage` is represented as a set of name/value pairs describing user-defined properties. Each name in `Baggage` MUST be associated with _exactly one value_.

When exporting to a flat system like Prometheus ("OTLP Metric points to Prometheus"), the compatibility specification carries instrumentation scope as prefixed labels (`otel_scope_name`, `otel_scope_version`, `otel_scope_<attr>`); in the reverse direction ("Prometheus Metric points to OTLP") those labels are dropped and the scope is rebuilt from them:

Source: https://github.com/open-telemetry/opentelemetry-specification/blob/v1.63.0/specification/compatibility/prometheus_and_openmetrics.md

> Prometheus exporters MUST by default add
> the scope name as the `otel_scope_name` label,
> the scope version as the `otel_scope_version` label,
> the scope schema URL as the `otel_scope_schema_url` label,
> the scope attributes as labels with `otel_scope_` prefix and following the rules
> described in the [`Metric Attributes`](#metric-attributes) section below,
> on all metric points, based on the scope the original data point was nested in.

For producer identity, semantic conventions define `service.namespace`, `service.name` and `service.instance.id` as distinct named resource attributes (not a positional path):

Source: https://github.com/open-telemetry/semantic-conventions/blob/v1.45.0/docs/registry/attributes/service.md

> | <a id="service-instance-id" href="#service-instance-id">`service.instance.id`</a> | ![Stable](https://img.shields.io/badge/-stable-lightgreen) | string | The string ID of the service instance. [4] | `627cc493-f310-47de-96bd-71410b7dec09` |
> | <a id="service-name" href="#service-name">`service.name`</a> | ![Stable](https://img.shields.io/badge/-stable-lightgreen) | string | Logical name of the service. [5] | `shoppingcart` |
> | <a id="service-namespace" href="#service-namespace">`service.namespace`</a> | ![Stable](https://img.shields.io/badge/-stable-lightgreen) | string | A namespace for `service.name`. [6] | `Shop` |

**Stated why.** The Resource SDK specification states why Resource is a first-class concept (not why there are three containers):

Source: https://github.com/open-telemetry/opentelemetry-specification/blob/v1.63.0/specification/resource/sdk.md

> The primary purpose of resources as a first-class concept in the SDK is
> decoupling of discovery of resource information from exporters. This allows for
> independent development and easy customization for users that need to integrate
> with closed source environments.

**Inferred.** Keeping Resource, Instrumentation Scope and event attributes as separate containers in OTLP avoids repeating process-level producer metadata on every span/log/metric point and prevents key collisions between producer identity and per-event attributes until an exporter must flatten them (as Prometheus compatibility does with `otel_scope_*` and `target_info`). Separating `Baggage` (request-scoped propagation context) from `Resource` (process/entity identity) keeps request context distinct from producer identity.

**No stated rationale found.** For the split into three containers as such, none in `resource/sdk.md` or `overview.md` (whose "Resources" section describes what a Resource captures); note that OTel Baggage does *not* automatically attach to every telemetry signal unless an explicit processor copies baggage entries into span/log attributes.

**Constraints.** Cross-language telemetry standard targeting heterogeneous backends (OTLP, Prometheus, Jaeger, cloud vendors). Its error-handling and trace SDK specifications forbid unhandled exceptions, advise against blocking in synchronous span-processor hooks (`OnStart`, `OnEnd`), and allow `Export` to block where the underlying synchronous API cannot cancel a blocked write:

Source: https://github.com/open-telemetry/opentelemetry-specification/blob/v1.63.0/specification/error-handling.md

> OpenTelemetry implementations MUST NOT throw unhandled exceptions at runtime.

Source: https://github.com/open-telemetry/opentelemetry-specification/blob/v1.63.0/specification/trace/sdk.md

> This method is called synchronously
> on the thread that started the span, therefore it should not block or throw

> `Export` MUST NOT block indefinitely, except when performing synchronous
> output through an API that does not support deadlines or
> cancellation of a blocked write.

**Costs and dissent.** Flattening three separate layers into flat backends (like Prometheus) requires prefix conventions (`otel_scope_*`) and joinable info metrics (`target_info`), adding query complexity.

**Producer identity.** Separate from per-event attributes: `Resource` carries `service.namespace`, `service.name` and `service.instance.id`, and `Instrumentation Scope` the emitting library. None of the sources read above names a tenant, and `Baggage` is defined only as "user-defined properties"; where a tenant would travel is not stated. In C8, a request about "every tenant / prefix" was met by mapping a `Resource` attribute, the container that carries producer identity, to an S3 prefix (`resource_attrs_to_s3`).

**Whole design.** Uses unordered key-value maps across three separate envelopes; does not have (a) an ordered path key, (b) tabular column declarations, or (c) Hive-style storage paths (see C8 for `awss3exporter`).

---

### B8. Grafana Loki stream labels, structured metadata and tenant

**What it does.** Read on 2026-12-05 (UTC) at Grafana Loki `v3.7.11` (`docs/sources/get-started/labels/structured-metadata.md`, `docs/sources/query/log_queries/_index.md`, `docs/sources/operations/multi-tenancy.md`). Loki separates three metadata mechanisms: (1) the flat tenant ID (`X-Scope-OrgID`), which is not a stream label; (2) indexed **stream labels** (low-cardinality key-value pairs defining a log stream); and (3) **structured metadata** (unindexed high-cardinality key-value pairs attached per log line). At query time, when a parser extracts a label whose key collides with an existing stream label, Loki appends `_extracted` to the extracted key so the original stream label is preserved:

Source: https://github.com/grafana/loki/blob/v3.7.11/docs/sources/query/log_queries/_index.md

> label key will be suffixed with the `_extracted` keyword to make the distinction between the two labels. You can forcefully override the original label using a [label formatter expression](#labels-format-expression). However, if an extracted key appears twice, only the first label value will be kept.

**Stated why.** Loki's documentation states why structured metadata was added alongside stream labels:

Source: https://github.com/grafana/loki/blob/v3.7.11/docs/sources/get-started/labels/structured-metadata.md

> Selecting proper, low cardinality labels is critical to operating and querying Loki effectively. Some metadata, especially infrastructure related metadata, can be difficult to embed in log lines, and is too high cardinality to effectively store as indexed labels (and therefore reducing performance of the index). Structured metadata is a way to attach metadata to logs without indexing them or including them in the log line content itself.

**Inferred.** Separating indexed stream labels from unindexed structured metadata reflects the same cardinality split seen in partitioned tables: indexing high-cardinality keys explodes stream/chunk counts, while dropping them loses queryability.

**No stated rationale found.** None missing for structured metadata; the original PR introducing `_extracted` was not traced.

**Constraints.** Log aggregation system indexing streams by label sets and storing compressed log chunks per tenant in object storage.

**Costs and dissent.** Users frequently misuse high-cardinality values (like user IDs or request IDs) as stream labels, causing index bloat and tiny chunks, which forced Loki to introduce structured metadata and document cardinality limits.

**Producer identity.** Separate from tenant (`X-Scope-OrgID`); producer identity (`service_name`, `app`, `cluster`) lives in stream labels, while high-cardinality identifiers (`pod`, `trace_id`, `user_id`) go in structured metadata.

**Whole design.** Keeps tenant flat and outside stream labels; does not map multi-level client keys into Hive-style object-storage paths.

---

### B9. Client-side bound context: `structlog`, Go `log/slog`, CPython `logging`, and brief comparables

These comparables directly address the client-side binding-and-override seam ("structlog-style binding" in `rough_ideas.md` L42).

- **`structlog`** (read 2026-12-05 UTC at `hynek/structlog` `26.1.0`, `docs/bound-loggers.md`, `docs/contextvars.md`, `docs/why.md`, `src/structlog/_base.py`). A *bound logger* wraps a *context dictionary*, changed via `bind()`, `unbind()` and `new()` (the pages read do not say whether its key order is kept, and `contextvars.md` passes an explicit `key_order` to its renderer); `structlog.contextvars` additionally provides `bind_contextvars` / `bound_contextvars` / `merge_contextvars` for task- or thread-local context. Bound values merge into every log call: each call copies the context and adds its keyword arguments to the copy (quoted below); that a keyword argument replaces a bound value of the same name follows from `event_dict.update(**event_kw)` in `_process_event` (`src/structlog/_base.py` at `26.1.0`).

  Source: https://github.com/hynek/structlog/blob/26.1.0/docs/bound-loggers.md

  > 1. A *context dictionary* that you can *bind* key-value pairs to. This dictionary is *merged* into each log entry that is logged from *this logger specifically*.

  > 1. Make a copy of its context -- now it becomes the *event dictionary*,
  > 2. Add the keyword arguments of the method call to the event dict.

  Source: https://github.com/hynek/structlog/blob/26.1.0/docs/why.md

  > Structured logging means that you don't write hard-to-parse and hard-to-keep-consistent prose in your log entries. Instead, you log *events* that happen in a *context* of key-value pairs.

  *Stated why:* incremental context binding avoids threading every contextual field through every log call while keeping events machine-parseable (`why.md`). *Costs and dissent:* `contextvars.md` explicitly remarks on terminology overload:

  Source: https://github.com/hynek/structlog/blob/26.1.0/docs/contextvars.md

  > We're sorry the word *context* means three different things in this itemization depending on ... context.

  *Producer identity:* carried in the same context dict if bound at startup, or added by a processor. *Whole design:* covers client-side binding/override into event fields (part of a and b), not ordered path semantics or storage paths (not c).

- **Go `log/slog`** (read 2026-12-05 UTC at `golang/proposal` commit `83ee2aaf`, `design/56345-structured-logging.md`, and `golang/go` `go1.27.4` `src/log/slog/logger.go`, `src/log/slog/handler.go`). `Logger.With(args...)` binds key-value attributes onto a derived logger, while `Logger.WithGroup(name)` appends a group name to an **ordered path of groups** that qualifies every subsequent attribute key (`TextHandler` renders `a.b.c=val`, `JSONHandler` nests `{"a": {"b": {"c": val}}}`).

  Source: https://github.com/golang/proposal/blob/83ee2aaf9fdcc1a1cf4bb4d20216fc979635cf04/design/56345-structured-logging.md

  > Sometimes it is useful to qualify all the attribute keys from a Logger.
  > For example, an application may be composed of multiple subsystems, some of
  > which may use the same attribute keys.
  > Qualifying each subsystem's keys is one way to avoid duplicates.
  > This can be done with `Logger.WithGroup`.
  > Duplicate keys can be avoided by handing each subsystem a `Logger` with a
  > different group.

  *Stated why:* Jonathan Amsterdam's design doc explicitly introduces ordered nested groups (`WithGroup`) to prevent key-name collisions across subsystems without forcing every handler to deduplicate flat keys. *Constraints:* Go standard-library structured logger. Its `Logger` methods return nothing (`func (l *Logger) Error(msg string, args ...any)`), a `Handler`'s `Handle` returns an `error` which `Logger.log` discards (`_ = l.Handler().Handle(ctx, r)`, `src/log/slog/logger.go` at `go1.27.4`, L248–L265) without recovering a panic from the handler, and "The built-in handlers acquire a lock before calling io.Writer.Write to ensure that each record is written in one piece."; in `handler.go`, `commonHandler.handle` takes the handler's mutex before writing; whether a duplicate key fails, or overrides a key bound with `With`, was not examined. *Costs and dissent:* the design records that dots inside a group or key name make the group structure ambiguous unless the keys are escaped:

  Source: https://github.com/golang/proposal/blob/83ee2aaf9fdcc1a1cf4bb4d20216fc979635cf04/design/56345-structured-logging.md

  > Keys inside groups consist of components (keys or group names) separated by
  > dots. No further escaping is performed. If it is necessary to reconstruct
  > the group structure of a key even in the presence of dots inside components,
  > use [HandlerOptions.ReplaceAttr] to escape the keys.

  *Producer identity:* subsystem identity can be expressed via `WithGroup` or bound via `With`. *Whole design:* ordered group path on a logger qualifying rendered fields (part of a and b), no storage paths (not c).

- **CPython `logging` (`extra=` and `LoggerAdapter`)** (read 2026-12-05 UTC at `python/cpython` `v3.15.2` `Lib/logging/__init__.py`, `python/cpython#76913`, `python/cpython#107292`). Passing `extra={...}` on a log call copies keys directly onto `LogRecord.__dict__`; if any key collides with a built-in `LogRecord` attribute (`name`, `msg`, `args`, `levelname`, etc.), `makeRecord` **raises `KeyError` at write time**:

  Source: https://github.com/python/cpython/blob/v3.15.2/Lib/logging/__init__.py

  > raise KeyError("Attempt to overwrite %r in LogRecord" % key)

  Historically, `LoggerAdapter.process` replaced the call's `extra` with the adapter's `extra`, silently discarding per-call `extra` kwargs (reported in issue `python/cpython#76913`, https://github.com/python/cpython/issues/76913). Python 3.13 added `merge_extra=True` (pull request `python/cpython#107292`, https://github.com/python/cpython/pull/107292) to merge both dicts while preserving backward compatibility via default `merge_extra=False`. *No stated rationale found:* none in `Lib/logging/__init__.py` for raising `KeyError` on a colliding `extra` key; the library documentation was not searched for one. *Constraints:* Python stdlib logging where `LogRecord` attributes and user `extra` fields share one Python object namespace (`__dict__`), causing runtime crashes on collision. *Producer identity:* logger hierarchy name (`foo.bar.baz`, dot-separated) is separate from `extra`. *Whole design:* client-side context only; fails loudly on field collision.

- **Brief client-side comparables** (read 2026-12-05 UTC):
  - **Logback / SLF4J MDC** (`logback.qos.ch/manual/mdc.html`): a per-thread string-to-string map (`MDC.put(key, val)`, `MDC.remove(key)`), unordered, where a later `put` overwrites the key; intended for diagnostic context like client/user IDs across multithreaded servers.
  - **Sentry SDK scopes** (`getsentry/sentry-docs` commit `a5397529`, `docs/platforms/python/enriching-events/scopes/index.mdx`): three fixed nested scopes—*Global scope* (app-wide, e.g., release), *Isolation scope* (per request), *Current scope* (per span)—merged in fixed precedence order:

    Source: https://github.com/getsentry/sentry-docs/blob/a5397529552732324952bf221c0c945e35ec3e16/docs/platforms/python/enriching-events/scopes/index.mdx

    > When sending an event to Sentry, the final data applied to the event is the result of merging the three scopes, applying data from each in turn. The global scope is applied first, followed by the isolation scope, and then the current scope.

    *Producer identity:* `release` lives on the global scope, and per-request data on the isolation scope (`scopes/index.mdx`); the DSN selects the project (`dsn-explainer.mdx` at `cb071ae4`, quoted below); that it binds an organisation, and that `environment` lives on the global scope, are **Unverified** (the pages read do not say).

    Source: https://github.com/getsentry/sentry-docs/blob/cb071ae4a65d0b1ada644131fc6f4c20dd285213/docs/concepts/key-terms/dsn-explainer.mdx

    > A DSN tells a Sentry SDK where to send events so the events are associated with the correct project.

    > you'll typically create separate projects for each component, each with their own DSN.
  - **Rust `tracing` spans** (`tokio-rs/tracing` commit `74fc079d`, `tracing/src/lib.rs`): spans form an explicit dynamic tree of entered contexts, each recording typed key-value fields; subscribers decide how to represent identical field names across nested parent/child spans.
  - **Micrometer** (`docs.micrometer.io/micrometer/reference/concepts/naming.html`): dot-separated meter names translated by `NamingConvention` per backend, with unordered tag key-value pairs; common tags are configured on the registry and merged with per-meter tags. *(DogStatsD's docs page returned only 238 bytes of shell HTML and was not examined; listed under "Candidates not examined".)*

---

## Group C: levels reaching storage paths, and end-to-end pipelines

For each table-format comparable below (C1–C4), the four costs named in the ticket—cardinality, small files, renaming or reordering a level, and changing the partition scheme—are recorded separately.

### C1. Hive-style directory layout

**What it does.** Read on 2026-12-04 and 2026-12-05 (UTC) at `apache/hive-site` commit `3604c2e` (`dynamicpartitions.md`, `configuration-properties.md`, `languagemanual-ddl.md`) and `apache/hive` `rel/release-4.2.1`. Table data is stored in nested directories `col1=val1/col2=val2/...` in the exact order of the table's `PARTITIONED BY` columns. Dynamic partitioning reads partition values from the last columns of the `SELECT` output and enforces hard safety caps (`hive.exec.max.dynamic.partitions` = 1000 total, `hive.exec.max.dynamic.partitions.pernode` = 100 per mapper/reducer, `hive.exec.max.created.files` = 100,000 per job).

Source: https://github.com/apache/hive-site/blob/3604c2eeb4ba505f2599e7741e5164a3ad7aa3b3/content/docs/latest/user/configuration-properties.md

> ##### hive.exec.max.dynamic.partitions
> * Default Value: `1000`
> * Added In: Hive 0.6.0
> Maximum number of [dynamic partitions]({{% ref "#dynamic-partitions" %}}) allowed to be created in total.
> ##### hive.exec.max.dynamic.partitions.pernode
> * Default Value: `100`
> * Added In: Hive 0.6.0
> Maximum number of [dynamic partitions]({{% ref "#dynamic-partitions" %}}) allowed to be created in each mapper/reducer node.

A dynamic partition whose value is null or an empty string is written under the name `hive.exec.default.partition.name` gives, `__HIVE_DEFAULT_PARTITION__` by default:

Source: https://github.com/apache/hive-site/blob/3604c2eeb4ba505f2599e7741e5164a3ad7aa3b3/content/docs/latest/user/configuration-properties.md

> The default partition name in case the dynamic partition column value is null/empty string or any other values that cannot be escaped.

**Stated why.** The dynamic partitions design document explains why directory path characters and length are constrained and why column order fixes directory nesting (quoted in B1):

Source: https://github.com/apache/hive-site/blob/3604c2eeb4ba505f2599e7741e5164a3ad7aa3b3/content/Development/designdocs/dynamicpartitions.md

> * string length is unlimited in theory, but HDFS/local FS directory name length is limited.
> * string value could contains special characters that is reserved in FS path names (such as '/' or '..').

**Inferred.** Hive's low default caps (100 partitions per node, 1,000 total) exist to prevent runaway dynamic inserts from exhausting HDFS NameNode memory, open file handles, and Metastore partition rows.

**No stated rationale found.** No single sentence in `configuration-properties.md` explains why the specific numbers 100 and 1,000 were chosen.

**Constraints.** HDFS/object-store directories and a Hive Metastore tracking every partition; the metastore, not the directory layout, is the partition catalog (B1), and the default layout names each partition's directory from its values.

**Costs and dissent (all four costs):**
- *Cardinality:* high-cardinality partition columns trip `hive.exec.max.dynamic.partitions` (1,000) and `pernode` (100), and explode directory and Metastore partition counts.
- *Small files:* each dynamic partition written by each mapper/reducer opens separate output files, capped by `hive.exec.max.created.files` (100,000).
- *Renaming or reordering a level:* because directory nesting encodes the exact order and names of `PARTITIONED BY` columns (`ds=2009-02-26/dept=2`), in the default layout, reordering levels or changing a partition column name changes the directory path every partition would have (a partition given its own `LOCATION` is not bound to it). No statement of an in-place reorder command was found in `languagemanual-ddl.md` (searched for partition column rename/reorder).
- *Scheme that changes:* Hive binds one partition layout to the whole table; changing the partition scheme requires creating a new table and rewriting/migrating existing data (explicitly contrasted by Iceberg's partition evolution docs in C2).

**Producer identity.** None built in.

**Whole design.** Canonical reference for (b) and (c); partition levels are table columns, not a scope key set by a producer apart from them (not a).

---

### C2. Apache Iceberg (hidden partitioning and partition evolution)

**What it does.** Read on 2026-12-04 and 2026-12-05 (UTC) at Apache Iceberg `apache-iceberg-1.12.0` (`docs/docs/partitioning.md`, `docs/docs/evolution.md`, `docs/docs/configuration.md`, `format/spec.md`). Iceberg replaces Hive's explicit partition columns and directory-dependent layout with **hidden partitioning**: a partition spec applies transforms (`identity`, `bucket`, `truncate`, `year`, `month`, `day`, `hour`) to regular data columns and stores each data file's partition tuple in manifest metadata, not by parsing directory paths. Iceberg also supports **partition evolution** (changing the partition spec without rewriting old data) and an optional **object-storage layout** (`write.object-storage.enabled = true`) that prepends a hash prefix to file paths. By default, files are written in the Hive storage layout (`aws.md`, quoted under "Stated why").

Source: https://github.com/apache/iceberg/blob/apache-iceberg-1.12.0/docs/docs/partitioning.md

> Other tables formats like Hive support partitioning, but Iceberg supports *hidden partitioning*.
> * Iceberg handles the tedious and error-prone task of producing partition values for rows in a table.
> * Iceberg avoids reading unnecessary partitions automatically. Consumers don't need to know how the table is partitioned and add extra filters to their queries.
> * Iceberg partition layouts can evolve as needed.

Source: https://github.com/apache/iceberg/blob/apache-iceberg-1.12.0/docs/docs/evolution.md

> Iceberg table partitioning can be updated in an existing table because queries do not reference partition values directly. When you evolve a partition spec, the old data written with an earlier spec remains unchanged. New data is written using the new spec in a new layout. Metadata for each of the partition versions is kept separately.

Source: https://github.com/apache/iceberg/blob/apache-iceberg-1.12.0/docs/docs/configuration.md

> | write.object-storage.enabled | false | Enables the object storage location provider that adds a hash component to file paths |
> | write.object-storage.partitioned-paths | true | Includes the partition values in the file path |

**Stated why.** Iceberg's authors explicitly designed hidden partitioning and metadata-tracked file lists to eliminate Hive's coupling between physical directory paths, user queries, and schema/partition changes (`partitioning.md`, `evolution.md`, above). For the hash prefix, Iceberg's AWS documentation states the reason, and says that the Hive storage layout is Iceberg's default:

Source: https://github.com/apache/iceberg/blob/apache-iceberg-1.12.0/docs/docs/aws.md

> Data stored in S3 with a traditional Hive storage layout can face S3 request throttling as objects are stored under the same file path prefix.

> Iceberg by default uses the Hive storage layout but can be switched to use the `ObjectStoreLocationProvider`.
> With `ObjectStoreLocationProvider`, a deterministic hash is generated for each stored file, with the hash appended
> directly after the `write.data.path`. This ensures files written to S3 are equally distributed across multiple
> [prefixes](https://aws.amazon.com/premiumsupport/knowledge-center/s3-object-key-naming-pattern/) in the S3 bucket;
> resulting in minimized throttling and maximized throughput for S3-related IO operations.

AWS's July 2018 announcement withdrew its earlier advice to *randomize* prefixes. Its current guide still says per-prefix capacity scales gradually (with possible 503 errors meanwhile) and that spreading requests across prefixes helps (the link embedded in Iceberg's sentence now redirects to AWS re:Post):

Source: https://aws.amazon.com/about-aws/whats-new/2018/07/amazon-s3-announces-increased-request-rate-performance/

> This S3 request rate performance increase removes any previous guidance to randomize object prefixes to achieve faster performance. That means you can now use logical or sequential naming patterns in S3 object naming without any performance implications.

Source: https://docs.aws.amazon.com/AmazonS3/latest/userguide/optimizing-performance.html

> Scaling of partitioned prefixes happens gradually and is not instantaneous.

**Inferred.** Because Iceberg's metadata manifests track every file's partition tuple and column min/max bounds independently of its path, Hive-style directories are optional cosmetic paths rather than the source of truth.

**No stated rationale found.** No numeric cardinality cap was stated in `partitioning.md` or `evolution.md`.

**Constraints.** Open table format with JSON/Avro snapshot and manifest metadata layers; readers consult manifests rather than listing object-store directories.

**Costs and dissent (all four costs):**
- *Cardinality:* over-partitioning still fragments files and bloats manifest lists, though Iceberg provides `bucket[N]` and `truncate[W]` transforms to bound cardinality. (No explicit numeric limit statement found in `partitioning.md`.)
- *Small files:* addressed by periodic file compaction (`docs/docs/maintenance.md`, fetched in survey C, not quoted).
- *Renaming or reordering a level:* partition fields reference source columns by field ID (`format/spec.md`), so renaming a source column does not break partitioning; changing partition field order creates a new partition spec version without moving old files (`evolution.md`).
- *Scheme that changes:* handled natively by partition evolution with split planning across old and new partition specs (`evolution.md`, above), without rewriting existing files.

**Producer identity.** None built in.

**Whole design.** Partition values are derived from table columns through transforms and tracked in metadata rather than read from paths, so no level is materialized into a column (not b); files are still written in the Hive storage layout by default (c, without paths as the source of truth); the source columns are table columns, not a scope key set by a producer apart from them (not a).

---

### C3. DuckLake partitioning

**What it does.** Read on 2026-12-04 and 2026-12-05 (UTC) at `duckdb/ducklake-web` commit `eaf9acc2` (`manifesto/index.md`, `docs/stable/duckdb/advanced_features/partitioning.md`, `docs/stable/duckdb/advanced_features/data_inlining.md`). DuckLake stores all table metadata—including partition specs and each file's partition values—in a standard SQL catalog database, while data lives in Parquet files. By default, unencrypted tables still write files using Hive-style directory paths, which operators can disable with `hive_file_pattern = false`. Partitioning can evolve over time with `ALTER TABLE ... SET PARTITIONED BY (...)`. For tiny writes, DuckLake supports **data inlining** directly into catalog tables to avoid creating small Parquet files.

Source: https://github.com/duckdb/ducklake-web/blob/eaf9acc230c8779d23cee28bd678b88b4f51d21e/docs/stable/duckdb/advanced_features/partitioning.md

> The partitioning keys for a file are stored in DuckLake. These keys do not need to be necessarily stored within the files, or in the paths to the files.

> > By default, unencrypted DuckLake tables use [Hive partitioning](https://duckdb.org/docs/current/data/partitioning/hive_partitioning).
> > If you want to avoid this style of partitions, you can opt out globally via `CALL my_ducklake.set_option('hive_file_pattern', false)`, or per schema/table by passing the `schema` or `table_name` argument.

Source: https://github.com/duckdb/ducklake-web/blob/eaf9acc230c8779d23cee28bd678b88b4f51d21e/docs/stable/duckdb/advanced_features/data_inlining.md

> When writing small changes to DuckLake, it can be wasteful to write each changeset to an individual Parquet file. DuckLake supports directly writing small changes to the metadata using _data inlining_.

**Stated why.** Mark Raasveldt and Hannes Mühleisen (named as authors on the DuckLake Manifesto, `manifesto/index.md`) wrote:

Source: https://github.com/duckdb/ducklake-web/blob/eaf9acc230c8779d23cee28bd678b88b4f51d21e/manifesto/index.md

> DuckLake simplifies lakehouses by using a standard SQL database for all metadata, instead of complex file-based systems, while still storing data in open formats like Parquet.

**Inferred.** Writing Hive-style paths by default while keeping the catalog database authoritative gives human readability and interoperability with plain Hive readers without making directory paths fragile or unchangeable.

**No stated rationale found.** No explicit numeric cardinality cap was found in `partitioning.md`.

**Constraints.** Requires a SQL catalog database reachable by writers and readers alongside object storage.

**Costs and dissent (all four costs):**
- *Cardinality:* no explicit numeric limit statement found in `partitioning.md`; high-cardinality partitions still split writes into separate Parquet files unless inlined or merged.
- *Small files:* explicitly called "wasteful" (`data_inlining.md`, above), mitigated by data inlining and `merge_adjacent_files` maintenance (`ducklake-merge-files.md`, fetched in survey C, not quoted).
- *Renaming or reordering a level:* partition metadata is stored in catalog tables (`ducklake_partition_info`, `ducklake_partition_column`, `ducklake_file_partition_value`), decoupled from file paths (`partitioning.md`).
- *Scheme that changes:* explicitly supported ("allows the partition layout of a table to evolve over-time as needed", `partitioning.md`) without rewriting old files.

**Producer identity.** None built in.

**Whole design.** Table format covering optional Hive-style (c), decoupled via SQL metadata; partition keys are table columns whose values are kept in the catalog, so no level is materialized into a column (not b) and there is no scope key set by a producer apart from them (not a).

---

### C4. Delta Lake partitioning and liquid clustering

**What it does.** Read on 2026-12-04 and 2026-12-05 (UTC) at Delta Lake `v4.4.1` (`PROTOCOL.md`, `docs/src/content/docs/best-practices.mdx`, `docs/src/content/docs/delta-clustering.mdx`). Delta Lake stores partition values in its JSON transaction log (`_delta_log`). While writers conventionally write `part1=value1/part2=value2/...` directories, the protocol explicitly forbids relying on directory paths. Delta 3.1+ introduced **liquid clustering** to replace static Hive-style partitioning and `ZORDER`.

Source: https://github.com/delta-io/delta/blob/v4.4.1/PROTOCOL.md

> directories that are named based on the partition values for data in that file (i.e. `part1=value1/part2=value2/...`). This directory format is only used to follow existing conventions and is not required by the protocol. Actual partition values for a file must be read from the transaction log.

**Stated why.** Delta's documentation states explicit cardinality and partition-size rules against over-partitioning, and motivates liquid clustering as a replacement when cardinality is high or access patterns evolve:

Source: https://github.com/delta-io/delta/blob/v4.4.1/docs/src/content/docs/best-practices.mdx

> - If the cardinality of a column will be very high, do not use that column for partitioning. For example, if you partition by a column `userId` and if there can be 1M distinct user IDs, then that is a bad partitioning strategy.
> - Amount of data in each partition: You can partition by a column if you expect data in that partition to be at least 1 GB.

Source: https://github.com/delta-io/delta/blob/v4.4.1/docs/src/content/docs/delta-clustering.mdx

> Liquid clustering improves the existing partitioning and `ZORDER` techniques by simplifying data layout decisions in order to optimize query performance. Liquid clustering provides flexibility to redefine clustering columns without rewriting existing data, allowing data layout to evolve alongside analytic needs over time.

**Inferred.** Delta Lake's shift from Hive-style partitioning toward liquid clustering is direct evidence from lakehouse authors that fixed directory partitioning breaks down under high cardinality, skew, small partitions (< 1 GB), and changing query dimensions.

**No stated rationale found.** None missing.

**Constraints.** Lakehouse transaction log (`_delta_log`) over Parquet files on object storage.

**Costs and dissent (all four costs):**
- *Cardinality:* explicitly warned against ("If the cardinality of a column will be very high, do not use that column for partitioning", `best-practices.mdx`).
- *Small files:* explicitly warned against ("a large number of small files" degrades reads and filesystem performance; target >= 1 GB per partition, `best-practices.mdx`).
- *Renaming or reordering a level:* the documentation read changes a table's partitioning by overwriting the table with `overwriteSchema`, and no in-place reorder of partition columns was found:

  Source: https://github.com/delta-io/delta/blob/v4.4.1/docs/src/content/docs/delta-batch.mdx

  > You replace the schema and partitioning of the table by setting the `overwriteSchema` option to `true`:

  For selective replacement of existing rows, `delta-batch.mdx` lists four options: `replaceWhere` (validates that incoming rows match an explicit predicate by default and performs an atomic replacement), `replaceUsing` and `replaceOn` (added in 4.3.0), and `partitionOverwriteMode` (dynamic partition overwrite, marked legacy since 4.3.0, with an explicit misplaced-row warning):

  Source: https://github.com/delta-io/delta/blob/v4.4.1/docs/src/content/docs/delta-batch.mdx

  > Dynamic partition overwrite, which overwrites all the existing data in each partition for which the write will commit new data. Legacy since Delta Lake 4.3.0; not recommended for new workloads.

  > A single row in the incorrect partition can lead to unintentionally overwriting an entire partition.

  Liquid clustering allows redefining clustering columns without rewriting existing data (`delta-clustering.mdx`).
- *Scheme that changes:* motivated liquid clustering directly ("Tables with access patterns that change over time", `delta-clustering.mdx`).

**Producer identity.** None built in.

**Whole design.** Table format; explicitly treats Hive directory structure as non-authoritative convention and moves away from it with liquid clustering.

---

### C5. Amazon Athena partition projection and BigQuery external Hive tables

**What it does.** Read on 2026-12-04 (UTC) from AWS Athena docs (`partition-projection.html`, `partition-projection-setting-up.html`) and Google Cloud BigQuery docs (`hive-partitioned-queries-gcs`). In **Athena partition projection**, an operator declares a path template (`storage.location.template`) and value domains in table properties so Athena computes S3 paths in memory without querying the AWS Glue Data Catalog. In **BigQuery external Hive tables** (`hive-partitioned-queries-gcs` now redirects to `hive-partitioned-queries`), the data must follow the default Hive layout, with `key=value` directories and the keys always in the same order; of BigQuery's three schema detection modes (`AUTO`, `STRINGS`, `CUSTOM`), `CUSTOM` takes each key's type from a template in the source URI prefix (`gs://my_bucket/my_table/{dt:DATE}/{val:STRING}`), and the page names no exception to the layout rule for it. A path that does not encode the key names fails detection, as do files whose keys are in different orders.

Source: https://docs.cloud.google.com/bigquery/docs/hive-partitioned-queries

> If the partition key names are not encoded in the directory path, partition schema detection fails.

> The Hive partitioning keys and the columns in the underlying files cannot overlap.

Source: https://docs.aws.amazon.com/athena/latest/ug/partition-projection.html

> In partition projection, Athena calculates partition values and locations using the table properties that you configure directly on your table in AWS Glue. The table properties allow Athena to 'project', or determine, the necessary partition information instead of having to do a more time-consuming metadata lookup in the AWS Glue Data Catalog.

Source: https://docs.aws.amazon.com/athena/latest/ug/partition-projection-setting-up.html

> For Value, specify a location that includes a placeholder for every partition column. Make sure that each placeholder (and the S3 path itself) is terminated by a single forward slash.

**Stated why.** Athena's docs state that partition projection avoids slow metadata catalog lookups on highly partitioned tables (`partition-projection.html`, above).

**Inferred.** Both systems show that raw object-storage Hive paths without a modern lakehouse manifest (Iceberg/DuckLake/Delta) push either heavy catalog-maintenance overhead onto operators or rigid path-template contracts onto readers.

**No stated rationale found.** BigQuery's page states its layout rules and detection modes (above) but gives no reason for them.

**Constraints.** Serverless query engines reading external files directly on S3 or GCS.

**Costs and dissent.** Partition projection assumes every projected path conforms to the fixed template and domain; arbitrary unbounded strings (`injected` type) require every query to supply an exact equality predicate or fail.

**Producer identity.** None built in.

**Whole design.** Query-side readers of (b) and (c); not a producer client (not a).

---

### C6. Fluentd (`fluent-plugin-s3`) and Fluent Bit (`s3` output)

**What it does.** Read on 2026-12-04 and 2026-12-05 (UTC) at `fluent/fluent-plugin-s3` `v1.8.6` (`docs/output.md`), `fluent/fluentd-docs-gitbook` commit `97e8a167` (`configuration/buffer-section.md`, `configuration/inject-section.md`, `filter/record_transformer.md`, `quickstart/life-of-a-fluentd-event.md`), `fluent/fluent-logger-python` commit `8dc9a431` (`README.rst`, `fluent/sender.py`), and `fluent/fluent-bit-docs` commit `32657ebf` (`pipeline/outputs/s3.md`). In both Fluentd and Fluent Bit, every event carries a **tag**—a dot-separated ordered string (such as `app.service.env`) set by the input source or producer. In Fluentd's S3 output, `path` and `s3_object_key_format` interpolate `${tag}`, time slices, and arbitrary record fields `${foo}` declared as `<buffer>` chunk keys (`<buffer tag,foo>`). In Fluent Bit's S3 output, `s3_key_format` directly indexes ordered segments of the tag (`$TAG[0]`, `$TAG[1]`, ...) split by `s3_key_format_tag_delimiters`.

Source: https://github.com/fluent/fluent-plugin-s3/blob/v1.8.6/docs/output.md

> For [`<buffer>`](https://docs.fluentd.org/configuration/buffer-section), you can use any record field in `path` / `s3_object_key_format`.

Source: https://github.com/fluent/fluent-bit-docs/blob/32657ebf0fc37129c4d4f40464e21c82cf3902fc/pipeline/outputs/s3.md

> Add `$TAG` in the format string to insert the full log tag. Add `$TAG[0]` to insert the first part of the tag in the S3 key. The tag is split into parts using the characters specified with the `s3_key_format_tag_delimiters` option.

**Stated why.** None found: the pages read (`docs/output.md`, `buffer-section.md`, `life-of-a-fluentd-event.md`, `s3.md`) describe tags, `<match>` routing and buffer chunk keys but state no reason for exposing tag parts and record fields as S3 key parts.

**Inferred.** Exposing tag parts and record fields as buffer chunk keys lets one output plugin organize S3 objects by event metadata, without a separate output plugin per target prefix. Because each distinct combination of `<buffer>` chunk keys opens an independent buffer chunk flushed as its own S3 object, high-cardinality tags or record keys directly multiply memory/disk chunks and small S3 objects.

**No stated rationale found.** No single design document was found stating why Fluent Bit adopted positional `$TAG[0]` indexing from `rewrite_tag` rather than a named map.

**Constraints.** Out-of-process log forwarding agents buffering events in memory/files before uploading objects to S3. Its Python client, by default, reports a failed send through `emit`'s return value; with `forward_packet_error=False`, an exception raised while building the packet propagates to the caller (`fluent/sender.py` at `8dc9a431`), and its asynchronous sender, which keeps the caller from blocking on the network, avoids blocking on a full queue only in circular mode, which discards the oldest event:

Source: https://github.com/fluent/fluent-logger-python/blob/8dc9a4312e45548ef0c3726cc3c5395191112ddb/README.rst

> If an error happens in `emit`, `emit` returns `False` and get an error object using `last_error` method.

> By doing so the thread doing the logging won't block even when the queue is full, the new event will be added to the queue by discarding the oldest one.

Its synchronous `FluentSender` sends under a lock over a socket with a 3-second default timeout and returns `False` on a send error (`fluent/sender.py` at `8dc9a431`).

**Costs and dissent.** `fluent-plugin-s3`'s README explicitly warns operators to watch S3 costs (`github.com/fluent/fluent-plugin-s3/issues/160`), and Fluentd's buffer docs distinguish blank chunk keys (one combined chunk) from keyed chunking. The issue the README links, opened by a user (`tomfitzhenry`, GitHub `NONE`), traces the cost to one S3 `HEAD` request per earlier file in a time slice before each upload, to find a free object name (`fluent/fluent-plugin-s3#160`).

**Producer identity.** Combined into the dot-separated tag by convention (e.g., `app.component.env`), though record fields can carry separate producer/tenant metadata.

**Whole design.** Fluentd holds a form of each of (a), (b) and (c), as "The maintainer's note" states them, through separately configured pieces. (a) An ordered, delimited `tag` is set at the source; a client library can bind a prefix and add a part on each write. (b) Filters optionally copy the tag, or one indexed part of it, into a named record field, and `fluent-plugin-s3` can write Parquet through an external `columnify` command. (c) S3 keys are built from the tag, record fields or (**Inferred**, below) the tag's indexed parts:

Source: https://github.com/fluent/fluent-logger-python/blob/8dc9a4312e45548ef0c3726cc3c5395191112ddb/README.rst

> For sending event, call `emit` method with your event. Following example will send the event to
> fluentd, with tag 'app.follow' and the attributes 'from' and 'to'.

> logger = sender.FluentSender('app', host='host', port=24224)

> logger.emit('follow', {'from': 'userA', 'to': 'userB'})

Source: https://github.com/fluent/fluentd-docs-gitbook/blob/97e8a167c63ce1205d83d3fcb7fb868c09a38fff/configuration/inject-section.md

> the field name to inject `tag`

Source: https://github.com/fluent/fluentd-docs-gitbook/blob/97e8a167c63ce1205d83d3fcb7fb868c09a38fff/filter/record_transformer.md

> * `tag_parts[N]` refers to the `Nth` part of the tag.

Source: https://github.com/fluent/fluentd-docs-gitbook/blob/97e8a167c63ce1205d83d3fcb7fb868c09a38fff/configuration/buffer-section.md

> # ${tag[1]} will be replaced with 2nd part of tag ("map" of "log.map"), zero-origin index

Source: https://github.com/fluent/fluent-plugin-s3/blob/v1.8.6/docs/output.md

> parquet (Need columnify command)

> This compressor uses an external [columnify](https://github.com/reproio/columnify) command.

It differs from the note's idea in four ways:

- Its levels are positional and unnamed. A level's name in a field, or in a `key=value` path segment, comes from collector configuration (**Inferred** from the parameters quoted; that `fluent-plugin-s3` accepts `${tag[N]}` rests on Fluentd's generic buffer placeholders).
- A client's per-write part is appended to its bound prefix rather than replacing it.
- The pieces are configured separately rather than offered as one feature.
- The tag also "Specifies the origin where an event comes from" (Terms), so it carries a producer's identity too.

---

### C7. Amazon Data Firehose dynamic partitioning and Kafka Connect S3 (`FieldPartitioner`)

**What it does.** Read on 2026-12-04 and 2026-12-05 (UTC) from AWS Firehose docs (`dynamic-partitioning.html`, `limits.html`), Confluent `kafka-connect-storage-common` `v13.1.6` (`FieldPartitioner.java`), and Aiven `cloud-storage-connectors-for-apache-kafka` `v3.4.5` (`s3-sink-connector/README.md`).

- **Amazon Data Firehose dynamic partitioning** extracts named partition keys from each JSON record (via inline `jq` or Lambda) and interpolates them into an S3 prefix template (including Hive-style `customer_id=!{partitionKeyFromQuery:customer_id}/...`). Firehose has a default quota of **500 active partitions** in the delivery buffer at once, which can be raised on request to 2,500 per stream (`buffering.html`, below).

  Source: https://docs.aws.amazon.com/firehose/latest/dev/dynamic-partitioning.html

  > Dynamic partitioning enables you to continuously partition streaming data in Firehose by using keys within data (for example, customer_id or transaction_id) and then deliver the data grouped by these keys into corresponding Amazon Simple Storage Service (Amazon S3) prefixes.

  Source: https://docs.aws.amazon.com/firehose/latest/dev/limits.html

  > is enabled, there is a default quota of 500 active partitions that can be created for that Firehose stream. The active partition count is the total number of active partitions within the delivery buffer.

- **Kafka Connect S3 `FieldPartitioner`** takes an ordered list of record field names (`partition.field.name`) and encodes them sequentially as `fieldName=fieldValue` directory segments in S3 (`encodePartition` loops over `fieldNames`, joining with `this.delim`, throwing `DataException` if a configured field is missing from the record schema).

  Source: https://github.com/confluentinc/kafka-connect-storage-common/blob/v13.1.6/partitioner/src/main/java/io/confluent/connect/storage/partitioner/FieldPartitioner.java

  > Field field = DataUtils.getNestedField(valueSchema, fieldName);
  > if (field == null) {
  >   throw new DataException("Field '" + fieldName + "' is not present in the schema.");
  > }

**Stated why.** AWS states that dynamic partitioning "minimizes the amount of data scanned, optimizes performance, and reduces costs of your analytics queries on Amazon S3" and "increases granular access to your data" (`dynamic-partitioning.html`).

**Inferred.** Both systems extract path levels from **regular record fields** rather than a separate client-side scope-path envelope, and both hit buffering limits as distinct active partition combinations grow (Firehose's active-partition quota, 500 by default and up to 2,500 on request; Kafka Connect's open writer per active partition).

**No stated rationale found.** `FieldPartitioner.java` states no reason for writing its fields as ordered `name=value` segments, nor why a missing partition field throws `DataException` rather than using a default folder; Aiven's S3 sink (`file.name.template`) templates S3 keys from the Kafka topic, partition, start offset, processing timestamp and record key (not record-value fields), without an explicit rationale for template syntax.

**Constraints.** Managed/distributed streaming delivery sinks buffering records per active output partition before flushing to S3.

**Costs and dissent.** Records past the active-partition quota go to an error prefix; the quota can be raised to 2,500, and beyond that AWS suggests more streams (`limits.html` says the same):

Source: https://docs.aws.amazon.com/firehose/latest/dev/buffering.html

> Once the number of active partitions reaches a limit of 500 per Firehose stream, the rest of the records in the Firehose stream are delivered to the specified S3 error bucket prefix (activePartitionExceeded).

> to request an increase of this quota up to 2500 active partitions per given Firehose stream. If you need more partitions, you can create more Firehose streams and distribute the active partitions across them.

**Producer identity.** Carried only if the producer puts it in a record field or Kafka topic name; separate from any built-in path envelope.

**Whole design.** Has (c) ordered `key=value/` S3 paths derived from record fields (which are already columns/fields in the record), but lacks (a), a scope key set by a producer apart from the record's fields, and so (b), materializing that key's levels into fields.

---

### C8. OpenTelemetry Collector `awss3exporter` and Vector `aws_s3`

**What it does.** Read on 2026-12-04 and 2026-12-05 (UTC) at `open-telemetry/opentelemetry-collector-contrib` `v0.166.0` (`exporter/awss3exporter/README.md`, `issues/37858`, `pull/39634`, `pull/41026`) and `vectordotdev/vector` `v0.63.0` (`website/cue/reference/components/sinks/aws_s3.cue`).

- **`awss3exporter`** writes telemetry batches to S3 under `s3_prefix` and time-based `s3_partition_format` (default `"year=%Y/month=%m/day=%d/hour=%H/minute=%M"`). PR `#39634` (fixing `#37858`) added `resource_attrs_to_s3`, which dynamically overrides `s3_prefix` (and later `s3_bucket` in `#41026`, https://github.com/open-telemetry/opentelemetry-collector-contrib/pull/41026, `bogdan-st`, GitHub `CONTRIBUTOR`) from a named OpenTelemetry Resource attribute, falling back to the static prefix if absent or empty.

  Source: https://github.com/open-telemetry/opentelemetry-collector-contrib/blob/v0.166.0/exporter/awss3exporter/README.md

  > | `s3_partition_format` | filepath formatting for the partition; See [strftime](https://www.man7.org/linux/man-pages/man3/strftime.3.html) for format specification. | "year=%Y/month=%m/day=%d/hour=%H/minute=%M" |

- **Vector `aws_s3`** builds S3 object keys from `<key_prefix><timestamp>-<uuidv4>.log[.gz]`, where `key_prefix` supports event-field templates (e.g., `date=2019-06-18/...`).

  Source: https://github.com/vectordotdev/vector/blob/v0.63.0/website/cue/reference/components/sinks/aws_s3.cue

  > Vector appends a [UUIDV4](\(urls.uuidv4)) token to ensure there are no naming conflicts in the unlikely event that two Vector instances are writing data at the same time.

**Stated why.** In `opentelemetry-collector-contrib#37858`, the requester (`Erog38`, GitHub `CONTRIBUTOR` — a contributor's request, not maintainer rationale: the issue's automated code-owner ping named `atoulme` and `pdelewski`, and the exporter's README at `v0.166.0` lists `Erog38` as a Code Owner beside `atoulme`, a role held later; PR `#39634` is also a contributor's, `yshengli`, GitHub `CONTRIBUTOR`, so neither is a statement by the project's maintainers; the exporter's README, quoted below, is the project's own documentation) described the operational pain of needing one exporter per tenant prefix, and PR `#39634` implemented mapping one resource attribute to `s3_prefix`:

Source: https://github.com/open-telemetry/opentelemetry-collector-contrib/issues/37858

> When mapping logs to an S3 bucket for cold storage, every tenant / prefix needs to be associated with a unique exporter. This leads to a problem trying to use the routing exporter to route logs from centralized collectors.

Source: https://github.com/open-telemetry/opentelemetry-collector-contrib/pull/39634

> Introduced the `resource_attrs_to_s3/s3_prefix` configuration field to enable mapping the S3 bucket prefix to an OpenTelemetry resource attribute. When this field is set, the S3 prefix is determined by the specified resource attribute, with `s3uploader/s3_prefix` used as a fallback if the attribute is missing or empty.

The exporter's README states what combining a fixed base prefix with an attribute-set prefix is for. Its example sets a two-segment value in one resource attribute:

Source: https://github.com/open-telemetry/opentelemetry-collector-contrib/blob/v0.166.0/exporter/awss3exporter/README.md

> This allows you to maintain consistent organizational structure (via base path) while dynamically routing different data types or services to specific subdirectories.

> # When resource attribute com.awss3.prefix = "service-a/metrics"
> environment/prod/service-a/metrics/YYYY/MM/DD/HH/mm

**Inferred.** In both exporters, the mapping from an attribute or event field to an S3 key prefix is configured in the collector or agent. The value it reads may hold several `/`-separated segments set by the producer (the README example above), but the exporter treats that value as one prefix and names none of its segments.

**No stated rationale found.** For Vector's event-field templating of `key_prefix`: `aws_s3.cue` at `v0.63.0` describes the option and states only why a UUID is appended (above). For why `resource_attrs_to_s3` reads one attribute rather than several: none in the README, `#37858` or `#39634`.

**Constraints.** Centralized telemetry collectors writing immutable time-partitioned batches to object storage.

**Costs and dissent.** Routing batches dynamically by attribute values requires splitting batches per destination prefix inside the collector, increasing small-object counts and S3 PUT requests when prefix cardinality is high.

**Producer identity.** In OTel `awss3exporter`, `resource_attrs_to_s3` pulls from the same `Resource` attribute bag that carries producer identity (`service.name`, etc.) if configured to do so.

**Whole design.** Collector-side mapping of one attribute or template into S3 prefixes, where the attribute's value may hold several unnamed `/` segments (partial c); not an ordered multi-level client scope path with optional column materialization.

---

### C9. Per-tenant block paths (Mimir, Cortex, Loki, Thanos) and brief storage comparables

- **Cortex / Mimir / Loki per-tenant object-storage paths** (read 2026-12-04 and 2026-12-05 UTC at Cortex `v1.22.0` `docs/blocks-storage/compactor.md`, `docs/blocks-storage/migrate-storage-from-thanos-and-prometheus.md`, Mimir `mimir-3.2.7` `pkg/compactor/compactor.go`, `pkg/storage/bucket/user_bucket_client.go`, and Loki `v3.7.11` `docs/sources/operations/storage/retention.md`). Loki stores each tenant's chunk objects under a `<tenant_id>/` prefix (`retention.md`, quoted below); Cortex's migration guide states the `<tenant-id>/` bucket prefix, the reason for it, and a tenant field (`"__org_id__": "<tenant-id>"`) in each block's `meta.json` (quoted below). Mimir's compactor wraps the bucket in a client whose code comment reads `// Inject the user/tenant prefix.` (`pkg/storage/bucket/user_bucket_client.go` at `mimir-3.2.7`, L14–L17, called from `pkg/compactor/compactor.go` L888). The compactor operates per tenant to merge blocks, maintain a per-tenant bucket index, and apply per-tenant retention and deletion policies:

  Source: https://github.com/cortexproject/cortex/blob/v1.22.0/docs/blocks-storage/migrate-storage-from-thanos-and-prometheus.md

  > Cortex isolates blocks on a per-tenant basis in the bucket and, for this reason, each tenant blocks should be uploaded to a different location in the bucket.

  Source: https://github.com/cortexproject/cortex/blob/v1.22.0/docs/blocks-storage/compactor.md

  > - Compact multiple blocks of a given tenant into a single optimized larger block. This helps to reduce storage costs (deduplication, index size reduction), and increase query speed (querying fewer blocks is faster).
  > - Keep the per-tenant bucket index updated.

  Source: https://github.com/grafana/loki/blob/v3.7.11/docs/sources/operations/storage/retention.md

  > Granular retention policies to apply retention at per tenant or per stream level are also supported by the Compactor.

  > | `<tenant_id>/` (for example, `fake/` in single-tenant mode, or your org ID per tenant) | Chunk objects (the log data). | Yes. These are the only objects a lifecycle rule should target. |

- **Thanos (chose otherwise: external labels, no tenant path by default)** (read 2026-12-04 and 2026-12-05 UTC at Thanos `v0.42.5`, `docs/operating/multi-tenancy.md`, `docs/components/receive.md` (https://github.com/thanos-io/thanos/blob/v0.42.5/docs/components/receive.md), `pkg/receive/handler.go`, `docs/proposals-done/201812-thanos-remote-receive.md`). Thanos separates tenant identification from storage paths by default: multi-tenancy is modelled with Prometheus **external labels** (`tenant_id` injected by Thanos Receive from the `THANOS-TENANT` header); when `--receive.split-tenant-label-name` is set, a label on each series names its tenant instead and "takes precedence over the HTTP header" (`receive.md`). A series without that label, or with an empty one, keeps the request's tenant. Receive validates the label, rejecting an invalid one (`errValidation`), and deletes it from the series before forwarding (`pkg/receive/handler.go` at `v0.42.5`, L898–L915). With no header, `--receive.default-tenant-id` applies (default `default-tenant`). Blocks share one bucket layout rather than partitioning paths by tenant (Thanos's `docs/storage.md` at `v0.42.5`, quoted below, names each block's directory by its ULID and keeps the block's external labels, some of which may be tenancy labels, in its `meta.json`):

  Source: https://github.com/thanos-io/thanos/blob/v0.42.5/docs/operating/multi-tenancy.md

  > Thanos supports multi-tenancy by using external labels. For such use cases, the [Thanos Sidecar](../components/sidecar.md) based approach with layered [Thanos Queriers](../components/query.md) is recommended.

  Source: https://github.com/thanos-io/thanos/blob/v0.42.5/docs/storage.md

  > TSDB Block means particularly a set of Blobs (files) in a single directory (or `prefix` if we talk in Object Storage terms) named with [ULID](https://github.com/ulid/spec) e.g `01ARZ3NDEKTSV4RRFFQ69G5FAV`.

  > * Some of those labels can be chosen as **tenancy** labels. This allows read, write and storage isolation mechanism.

  *Stated why:* the Receive design proposal (`owner: brancz` in its front matter), linked from `receive.md`, states why each tenant gets its own TSDB and why one bucket may hold every tenant:

  Source: https://github.com/thanos-io/thanos/blob/v0.42.5/docs/proposals-done/201812-thanos-remote-receive.md

  > To prevent data leaking at the database level, each tenant has an individual TSDB instance, meaning a single Thanos receiver may manage multiple TSDB instances.

  > As tenant's data within object storage are separate objects, it may be enough separation to have a single bucket for all tenants, however, this architecture supports any setup of tenant to object storage bucket combination.

  *No stated rationale found:* `multi-tenancy.md` gives none for using external labels; for the split-tenant label, none in `receive.md`'s flag text; the pull request that added it was not traced. *Constraints:* not examined beyond the proposal. *Producer identity:* one flat label set, with the tenant label beside target labels (see "A producer's identity as levels"). *Whole design:* the tenant is a label, not a path level; none of (a), (b) or (c).

  *Costs and dissent:* Thanos's own doc warns that label-enforced multi-tenancy requires trusting ingestion or proxies ("the wrong configuration could leak data", `multi-tenancy.md`).

- **Apache Hudi and Apache Paimon (brief)** (read 2026-12-05 UTC from `hudi.apache.org/docs/key_generation/` and `apache/paimon` `release-2.1.1` `docs/docs/concepts/basic-concepts.md`). Hudi extracts partition paths via configurable key generators (`hoodie.datasource.write.partitionpath.field`), with Hive-style partitioning optional. Paimon divides tables by one or more partition columns (`dt=2026-09-10`) so "Partition filters let readers skip unrelated partitions and let maintenance jobs target a subset of the table."

  Source: https://github.com/apache/paimon/blob/release-2.1.1/docs/docs/concepts/basic-concepts.md

  > Partitions divide a table by column values, such as `dt=2026-09-10`. A table can have one or more
  > partition keys, or be unpartitioned. Partition filters let readers skip unrelated partitions
  > and let maintenance jobs target a subset of the table.

- **Amazon S3 key prefixes (brief)** (read 2026-12-04 UTC from `docs.aws.amazon.com/AmazonS3/latest/userguide/optimizing-performance.html`): S3 uses key prefixes as the unit of automatic request-rate scaling:

  Source: https://docs.aws.amazon.com/AmazonS3/latest/userguide/optimizing-performance.html

  > Amazon S3 supports at least 3,500 PUT/COPY/POST/DELETE or 11,000 GET/HEAD requests per second per partitioned prefix and automatically scales to higher request rates as your traffic grows.

---

## Terms

Each term below is traced to a defining primary source, with its meaning there and how that meaning compares with an ordered multi-level scope key on a write. Terms are listed without ranking or recommendation.

- **Bounded context** — Eric Evans, *Domain-Driven Design Reference* (2015-03, CC BY 4.0, PDF p. vi and p. 2):

  Source: https://www.domainlanguage.com/wp-content/uploads/2016/05/DDD_Reference_2015-03.pdf

  > A description of a boundary (typically a subsystem, or the work of a particular team) within which a particular model is defined and applicable.

  > Explicitly define the context within which a model applies. Explicitly set boundaries in terms of team organization, usage within specific parts of the application, and physical manifestations such as code bases and database schemas.

  *Comparison:* In DDD, a bounded context is a static software-design and linguistic boundary (a subsystem, codebase, team ownership boundary, or database schema within which domain terms keep one consistent meaning). It is **not** a per-row runtime key, an ordered multi-level path, or a data-isolation/partitioning identifier carried on a write.

- **Key path** — W3C Indexed Database API 3.0 (read 2026-12-04 UTC) and Swift Evolution SE-0161 (`swiftlang/swift-evolution` commit `78667c8f`, read 2026-12-04 UTC):

  Source: https://www.w3.org/TR/IndexedDB-3/

  > A key path is a string or list of strings that defines how to extract a key from a value.

  Source: https://github.com/swiftlang/swift-evolution/blob/78667c8f4a86c4a1b3bdf9046bcc374bd25adbb5/proposals/0161-key-paths.md

  > We propose a family of concrete _Key Path_ types that represent uninvoked references to properties that can be composed to form paths through many values and directly get/set their underlying values.

  *Comparison:* In IndexedDB and Swift, "key path" means a traversal expression that *extracts* a property from an object or value, not a runtime scope value attached to a row. **Unverified:** the same meaning in Cocoa Key-Value Coding, which SE-0161 names only in its title and through `#keyPath`.

- **Tenant** — NIST SP 800-145 (*The NIST Definition of Cloud Computing*, read 2026-12-04 UTC), Kubernetes Multi-tenancy concept docs (`kubernetes/website` commit `40a05bf4`, read 2026-12-04 UTC), and this repository's glossary (`docs/project/glossary.md` L34):

  Source: https://nvlpubs.nist.gov/nistpubs/Legacy/SP/nistspecialpublication800-145.pdf

  > The provider’s computing resources are pooled to serve multiple consumers using a multi-tenant model, with different physical and virtual resources dynamically assigned and reassigned according to consumer demand.

  Source: https://github.com/kubernetes/website/blob/40a05bf417ea3517f175df144c56b1a66bc6e43b/content/en/docs/concepts/security/multi-tenancy.md

  > there is no single definition for a "tenant". Rather, the definition of a tenant will vary depending on whether multi-team or multi-customer tenancy is being discussed.

  *Comparison:* No defining source was found. NIST SP 800-145 uses "multi-tenant model" to describe resource pooling without defining a tenant (the word occurs once in it), and the Kubernetes page states that there is no single definition. Both use the word for a consumer, team or customer sharing a provider's resources. This repository's glossary defines it as "An opaque identifier a row may be attributed to." (`docs/project/glossary.md` L34), and the brief ties it to "Per-tenant segmentation" (`rough_ideas.md` L15). In the sources read, a tenant is one unit sharing a platform, not a path of levels; Keystone's nested projects (A7), formerly "tenants", form a hierarchy of such units.

- **Namespace** — Kubernetes Glossary (`kubernetes/website` commit `40a05bf4`), Amazon CloudWatch concepts (read 2026-12-04 UTC), Apache Iceberg (`Namespace.java`, A8), and this repository's glossary (`docs/project/glossary.md` L33):

  Source: https://github.com/kubernetes/website/blob/40a05bf417ea3517f175df144c56b1a66bc6e43b/content/en/docs/reference/glossary/namespace.md

  > An abstraction used by Kubernetes to support isolation of groups of resources within a single cluster.

  Source: https://docs.aws.amazon.com/AmazonCloudWatch/latest/monitoring/cloudwatch_concepts.html

  > A namespace is a container for CloudWatch metrics. Metrics in different namespaces are isolated from each other, so that metrics from different applications are not mistakenly aggregated into the same statistics.

  > There is no default namespace.

  Source: https://github.com/apache/iceberg/blob/apache-iceberg-1.12.0/api/src/main/java/org/apache/iceberg/catalog/Namespace.java

  > /** A namespace in a {@link Catalog}. */

  > public static Namespace of(String... levels) {

  *Comparison:* In Kubernetes and CloudWatch, a namespace isolates a group of resources or metrics. In Iceberg, it is an ordered array of string levels naming where tables sit in a catalog. All three group objects (resources, metrics, tables) rather than mark a row; Iceberg's shares the ordered-levels shape. In this repository's glossary, "Namespace" is "A name that groups tables." (`docs/project/glossary.md` L33). Whether a namespace promises more than a name, and whether every table belongs to exactly one, are open questions 9 and 10.

- **Partition key / hierarchical partition key / partition column** — Apache Cassandra (`cassandra-5.0.9` `ddl.adoc`), Amazon DynamoDB (`HowItWorks.CoreComponents.html`), Azure Cosmos DB (A4), DuckDB (`hive_partitioning.md`, B4), and Apache Hive (B1):

  Source: https://github.com/apache/cassandra/blob/cassandra-5.0.9/doc/modules/cassandra/pages/developing/cql/ddl.adoc

  > It is the first component of the primary key definition. It can be a single column or, using an additional set of parenthesis, can be multiple columns.

  Source: https://docs.aws.amazon.com/amazondynamodb/latest/developerguide/HowItWorks.CoreComponents.html

  > Referred to as a composite primary key, this type of key is composed of two attributes. The first attribute is the partition key, and the second attribute is the sort key. DynamoDB uses the partition key value as input to an internal hash function.

  Source: https://github.com/duckdb/duckdb-web/blob/abe8ff78d5d4f9f26c48188f4ad0c62dec08b569/docs/2.0/data/partitioning/hive_partitioning.md

  > Hive partitioning is a [partitioning strategy](https://en.wikipedia.org/wiki/Partition_(database)) that is used to split a table into multiple files based on **partition keys**. The files are organized into folders. Within each folder, the **partition key** has a value that is determined by the name of the folder.

  *Comparison:* "Partition key" describes how storage splits data across nodes or files (a storage/physical layout concern), whereas in Transect's specification storage and object-store layout sit outside `Includes` (`docs/specs/transect-client.allium` L40).

- **Distinguished name (DN) / relative distinguished name (RDN)** — RFC 4512 §2.3.1–2.3.2 (read 2026-12-04 UTC):

  Source: https://www.rfc-editor.org/rfc/rfc4512.txt

  > Each entry is named relative to its immediate superior. This relative name, known as its Relative Distinguished Name (RDN) [X.501], is composed of an unordered set of one or more attribute value assertions (AVA) consisting of an attribute description with zero options and an attribute value.

  > An entry's fully qualified name, known as its Distinguished Name (DN) [X.501], is the concatenation of its RDN and its immediate superior's DN.

  > The following are examples of string representations of RDNs
  > [RFC4514]:
  > UID=12345
  > OU=Engineering
  > CN=Kurt Zeilenga+L=Redwood Shores
  > The last is an example of a multi-valued RDN; that is, an RDN
  > composed of multiple AVAs.

  > UID=nobody@example.com,DC=example,DC=com

  *Comparison:* A DN is an ordered sequence of RDNs (`OU=Sales,O=ACME,C=US`) identifying a position in a tree, and each RDN is an unordered set of one or more attribute value assertions, so one level may carry several named pairs; comes specifically from X.500/LDAP directory trees. A DN names one entry's position in a directory tree: it shares an ordered sequence of named levels with an ordered key map, and differs in three ways: one level may carry several named pairs (the multi-valued RDN `CN=Kurt Zeilenga+L=Redwood Shores` above), where each position of a map would hold one key and its value (**Inferred** from the word "map"); the same attribute may name more than one level (`DC=example,DC=com` above), where a map's keys would usually be unique (**Inferred**, likewise); and it names an entry rather than being a value attributed to a row.

- **Resource name / ARN** — Google AIP-122 (`aip-dev/google.aip.dev` commit `b78e92a9`, read 2026-12-04 UTC) and AWS IAM ARN reference (read 2026-12-04 UTC):

  Source: https://github.com/aip-dev/google.aip.dev/blob/b78e92a9bfdaa03013e32325ba84068ebc570cd8/aip/general/0122.md

  > Resource name components **should** usually alternate between collection identifiers (example: `publishers`, `books`, `users`) and resource IDs (example: `123`, `les-miserables`, `vhugo1802`).

  Source: https://docs.aws.amazon.com/IAM/latest/UserGuide/reference-arns.html

  > Amazon Resource Names (ARNs) uniquely identify AWS resources.

  *Comparison:* AIP-122 alternates named collection keys and values in a `/`-delimited ordered path (`publishers/123/books/les-miserables`), structurally close to an ordered key-value path; an AWS ARN is a fixed colon-separated prefix (`arn:partition:service:region:account-id:`) followed by a service-specific resource part (`resource-id`, `resource-type/resource-id` or `resource-type:resource-id`) that may hold a path or a qualifier (`reference-arns.html`). Both identify *API resources* rather than scoping a batch of telemetry rows.

- **Topic / subject / routing key / logger name** — OASIS MQTT 5.0 §4.7.1.1 (read 2026-12-05 UTC), NATS subjects (`nats-io/nats.docs` commit `f115becf`), RabbitMQ exchanges (`rabbitmq/rabbitmq-website` commit `6f332c67`), CPython `logging.rst` (`v3.15.2`):

  Source: https://docs.oasis-open.org/mqtt/mqtt/v5.0/os/mqtt-v5.0-os.html

  > The forward slash (‘/’ U+002F) is used to separate each level within a topic tree and provide a hierarchical structure to the Topic Names.

  Source: https://github.com/nats-io/nats.docs/blob/f115becf6563e3bbe16bb94cbf87bfceb84199c1/nats-concepts/subjects.md

  > The `.` character is used to create a subject hierarchy.

  Source: https://github.com/rabbitmq/rabbitmq-website/blob/6f332c6726b702124b7449ead8347824b1cd58b4/docs/exchanges.md

  > For the purpose of routing, the keys are separated into segments by `.`.

  Source: https://github.com/python/cpython/blob/v3.15.2/Doc/library/logging.rst

  > The ``name`` is potentially a period-separated hierarchical value, like ``foo.bar.baz`` (though it could also be just plain ``foo``, for example).

  *Comparison:* All four are positional delimited strings used for publish/subscribe routing or logger inheritance. Their shape is an ordered path of unnamed levels, the note's "array path" form; none carries named level keys, the "ordered key map" form. Each names a routing destination or a logger, not a scope a row is attributed to.

- **Label / dimension / attribute / tag** — Prometheus (`data_model.md`), CloudWatch (`cloudwatch_concepts.html`), OpenTelemetry (`specification/common/README.md`, `v1.63.0`), Graphite (`tags.rst`), Fluentd/Fluent Bit (C6):

  Source: https://github.com/prometheus/docs/blob/9124693ff7c4fbd447c53af355dfd7c224a8f7c0/docs/concepts/data_model.md

  > Every time series is uniquely identified by its metric name and optional key-value pairs called labels.

  > Labels with an empty label value are considered equivalent to labels that do not exist.

  Source: https://docs.aws.amazon.com/AmazonCloudWatch/latest/monitoring/cloudwatch_concepts.html

  > A dimension is a name/value pair that is part of the identity of a metric.

  Source: https://github.com/open-telemetry/opentelemetry-specification/blob/v1.63.0/specification/common/README.md

  > An `Attribute` is a key-value pair, which MUST have the following properties:

  Source: https://github.com/fluent/fluentd-docs-gitbook/blob/97e8a167c63ce1205d83d3fcb7fb868c09a38fff/quickstart/life-of-a-fluentd-event.md

  > `tag`: Specifies the origin where an event comes from.

  *Comparison:* "Label", "dimension" and "attribute" denote unordered key-value pairs on a metric or event; "tag" means unordered key-value pairs in Graphite and Micrometer (and, **Unverified**, Sentry), but in Fluentd means a dot-separated string that "Specifies the origin where an event comes from" and is used for routing.

- **Resource / instrumentation scope / baggage / context / group / subspace / directory / dataset / scope (Sentry)**, each with its defining source:
  - *Resource* (OpenTelemetry `specification/overview.md` and `specification/resource/sdk.md`, `v1.63.0`):

    Source: https://github.com/open-telemetry/opentelemetry-specification/blob/v1.63.0/specification/overview.md

    > `Resource` captures information about the entity for which telemetry is
    > recorded.

    > `Resource` may capture an entire hierarchy of entity identification.

    Source: https://github.com/open-telemetry/opentelemetry-specification/blob/v1.63.0/specification/resource/sdk.md

    > There is no need to guarantee the order of the attributes.

    *Comparison:* names the entity telemetry is recorded for, attached once to a provider (B7) rather than named on a write; it may describe a hierarchy of entities, held as attributes whose order is not kept.
  - *Instrumentation scope* (OpenTelemetry `specification/common/instrumentation-scope.md`, `v1.63.0`):

    Source: https://github.com/open-telemetry/opentelemetry-specification/blob/v1.63.0/specification/common/instrumentation-scope.md

    > A logical unit of software with which the emitted telemetry can be
    > associated.

    *Comparison:* identifies the unit of software emitting telemetry (usually an instrumentation library; also a module, package, class or plugin), which is a producer's identity (ticket 31's subject), not a scope a row is attributed to.
  - *Baggage* (OpenTelemetry `specification/baggage/api.md`, quoted in B7): name/value pairs, each name with exactly one value, propagated in a request's `Context`. *Comparison:* named pairs like an ordered key map, but unordered, and not attached to telemetry unless a processor copies them (B7).
  - *Context* (`structlog`, B9): a dictionary of key-value pairs bound to a logger and merged into each entry. *Comparison:* bound on a logger, with a call's keyword arguments replacing bound values of the same name (B9), as a write's tenant overrides its handle's here; its keys carry no level meaning, and `structlog` notes that *context* means three things in its own documentation (B9).
  - *Group* (Go `log/slog`, B9): an ordered path of group names that qualifies attribute keys. *Comparison:* an ordered path bound on a logger; it qualifies keys rather than carrying values of its own.
  - *Subspace* and *directory* (FoundationDB, A5):

    Source: https://github.com/apple/foundationdb/blob/7.4.8/documentation/sphinx/source/developer-guide.rst

    > An instance of the class stores a prefix used to identify the namespace and automatically prepends it when encoding tuples into keys.

    *Comparison:* a directory is an ordered path of strings of any depth, named by the application and mapped to a short key prefix (A5); the path addresses where keys are stored, not a value carried by a row.
  - *Dataset* (Elastic Common Schema, B5):

    Source: https://github.com/elastic/ecs/blob/v9.5.0/schemas/data_stream.yml

    > The field can contain anything that makes sense to signify the source of the data.

    > A user defined namespace. Namespaces are useful to allow grouping of data.

    *Comparison:* `dataset` names the data's source (read here as a kind of producer, **Inferred**, B5) and `namespace` a user's grouping; both are fixed parts of a three-part name, each mapped into a `constant_keyword` field (B5).
  - *Scope* (Sentry, B9): three fixed scopes merged in a fixed order. *Comparison:* fixed in number and order; each holds event data, not one level of a key.

- **Existing repository vocabulary (`docs/project/glossary.md`).** The repository already assigns specific meanings to `Table` (L29), `Keyed state table` (L31), `Namespace` (L33), `Tenant` (L34), `Unattributed` (L35), `Dropped tenant` (L36), `Confluence` (L37) and `Client handle` (L41). Several external terms above (`namespace`, `key`, `context`, `scope`) already appear in or adjacent to the specification.

---

## A producer's identity as levels

Across the comparables surveyed here, producer identity (which application, service, component or instance wrote a record) and scope/tenant identity are treated in four distinct ways. Unless an entry below names a reason, why a comparable keeps the two as one key or two was not searched for:

1. **Two separate keys (the majority among telemetry and multi-tenant systems):**
   - **Mimir, Loki, Cortex (A1, B8):** tenant is out-of-band (`X-Scope-OrgID`); producer identity (`job`, `instance`, `service_name`) lives in metric or stream labels.
   - **VictoriaMetrics (A6):** tenant is numeric `(accountID, projectID)`; producer identity lives in metric labels.
   - **Apache Pulsar (A3), Kubernetes (A2), FoundationDB (A5), OpenStack Keystone (A7):** tenant/namespace/directory/project scopes resources; producer or client identity is separate connection/auth metadata.
   - **CPython `logging` (B9):** hierarchical logger name (`foo.bar.baz`) identifies the emitting component separately from per-call `extra`.
2. **One combined key or shared flat map:**
   - **Elastic data streams (B5):** combines source/integration (`dataset`, read as a kind of producer, **Inferred**, B5) and user scope (`namespace`) into one fixed three-part stream name `{type}-{dataset}-{namespace}`.
   - **Fluentd / Fluent Bit (C6):** by convention encodes both source/component and scope into one dot-separated `tag`, though record fields can keep them separate.
   - **Prometheus (B6) and Thanos (C9):** share one label representation. In Prometheus, target identity (`job`, `instance`) and scraped labels sit in one flat label map, with `honor_labels` / `exported_` conflict rules; globally configured `external_labels` are unaffected by `honor_labels` and are applied only to a series that lacks the label (B6). In Thanos, Receive takes the tenant from a request header and gives each tenant's blocks a `tenant_id` label (C9); a series may instead name its own tenant through the label set by `--receive.split-tenant-label-name`, which overrides the header and is removed before forwarding (C9). For labels set with Receive's `--label` flag, `storage.md` says a same-named series label "will be masked with what receiver has specified". Whether the same holds for the `tenant_id` label was not examined.
   - **Go `log/slog` (B9), `structlog` (B9) and Sentry scopes (B9):** allow both application-wide/subsystem context and per-request context to merge into the same event output (with `slog`'s `WithGroup` qualifying keys to avoid collisions, and Sentry's DSN selecting a project, kept apart from scope tags).
3. **Not modelled by the system:** storage formats and engines (Hive B1/C1, Spark B2, Arrow B3, DuckDB B4, Iceberg C2, DuckLake C3, Delta Lake C4, Athena/BigQuery C5, Cosmos DB A4, Firehose/Kafka Connect C7) have no built-in producer-identity concept separate from user columns.
4. **No tenant key in the sources read:**
   - **OpenTelemetry (B7):** producer identity lives in `Resource` (`service.namespace`, `service.name`, `service.instance.id`) and the emitting library in `Instrumentation Scope`, apart from per-event attributes; no source read names a tenant, so whether a tenant would be kept apart is not stated. `awss3exporter` can route on a `Resource` attribute, the container that carries producer identity (C8).

### Comparison with Ticket 31

Ticket 31's research file (`.scratch/client-spec/research/31-how-an-application-and-its-components-identify-themselves.md`, read on 2026-12-05 UTC in sibling worktree `ticket/31-research-how-an-application-and-its-components-identify-themselves` at commit `38019b2`, unchanged at `07f09c6`, where it is marked complete and handed back on 2026-12-04 UTC; not edited) surveys producer identity and asks the same one-key-or-two question. On the six systems both files cover:

- **Grafana Mimir, Grafana Loki and Cortex:** both files record, for Mimir and Loki, that the tenant travels apart in `X-Scope-OrgID` and that producer identity travels in metric or stream labels. Ticket 31 also records that no source it lists states why the two are kept apart (its C5, "Stated why"); this file did not search for that reason (A1, "Producer identity"). Both also record Mimir's guidance that an authenticating reverse proxy injects the tenant ID (A1; ticket 31 C5.2), on which ticket 31 rests an **Inferred** why. They differ on Cortex: ticket 31's C5 reads Cortex `v1.22.0` documents beside Mimir and Loki but states its kept-apart finding for Mimir and Loki only, citing Cortex for HA-pair handling and for its stated reason for adding a tenant label only to cross-tenant federated query results ("series in different tenants might have exactly the same labels"); this file states the same two-key shape for Cortex as well (A1), with no reason for it.
- **OpenTelemetry:** both files agree that producer identity lives in `Resource` (`service.*`) and emitting software in `Instrumentation Scope`, apart from per-event attributes. Neither file finds a tenant key in the OpenTelemetry sources it read: ticket 31 records no tenant concept beyond OTEP 4665's motivation, and warns that the files it read do not say OpenTelemetry keeps a tenant out of the Resource (its A1, "The exporter carries generic headers"); this file places OpenTelemetry under "No tenant key in the sources read" (above). This file also examines `Baggage` (B7) and `awss3exporter`'s `resource_attrs_to_s3` (C8), where operators can route on a resource attribute.
- **Prometheus:** both files record that Prometheus attaches target identity (`job`, `instance`) server-side in the same flat label set as metric labels, and both quote the same `honor_labels` / `exported_` passage of `docs/configuration/configuration.md` at `v3.16.0` (B6; ticket 31 A2.4, A2.5). Ticket 31 records that Prometheus has no tenant concept in the sources it read and classes it under "No tenant concept"; this file did not examine that, and classes Prometheus with Thanos under "One combined key or shared flat map" for its shared label map (above). Ticket 31 quotes Prometheus's stated reasons for server-side attachment; this file adds how `external_labels` meet a series' own labels (B6) and Thanos's external-label tenancy (C9).
- **Elastic Common Schema (ECS):** the two files classify Elastic differently, on two readings of the same `data_stream.yml` at `v9.5.0`. Ticket 31 places it under "Kept apart" because `data_stream.namespace` is distinct from `service.*` and `organization.*` (while noting ECS's own example puts an application name in `data_stream.namespace`), and reads the dataset, not the producer, as what decides the stream (its B2, **Inferred**). This file (B5) places it under "One combined key" because it reads `data_stream.dataset`, which "can contain anything that makes sense to signify the source of the data", as a kind of producer (**Inferred**), inside the same three-part name as `data_stream.namespace`; it did not read `service.*` or `agent.*`.
- **Sentry:** difference in depth. Ticket 31 read Sentry's DSN and project guidance (`sentry-docs` commit `cb071ae4a65d`) and reports two readings (Inferred): the DSN's project scopes stored data, while Sentry also advises one project per service or component, so scope key and component identity may coincide. This file read `scopes/index.mdx` (`a5397529`) and also reads the DSN guide (`cb071ae4`), which states that a DSN selects a project and that separate components typically get separate projects. Whether the project and a component's identity coincide in a deployment is **Inferred** in both files (B9).
- **Apache Kafka:** different layers examined. Ticket 31 examines client identity (`client.id`, broker-assigned user principal, `transactional.id`, Kafka Streams `application.id`) and pairs principal with `client.id` for quotas; this file examined KIP-37 topic/namespace hierarchy (A8) and did not examine Kafka's client principals or `client.id`.

---

## Comparables that chose otherwise

- **Single flat opaque tenant (A1: Mimir, Loki, Cortex):** kept a single flat string (`X-Scope-OrgID`), with `/` "not supported" (Cortex) and `.` and `..` not valid "For security reasons" (Mimir); **Inferred** (A1): so that it maps safely to a single top-level object-storage prefix (`<bucket>/<tenant>/`). Cross-tenant queries were added later via query-side `|` federation (`cross-tenant-query-federation.md`), so that queries can span departments kept as separate tenants; no source checked says this was chosen over a write-time hierarchy.
- **Flat cluster namespaces (A2: Kubernetes):** did not take up native nested namespaces: a request for them was closed as "effectively requesting restructuring the entire Kubernetes API" and "unlikely to make progress as an issue", with an invitation to propose a KEP (`kubernetes/kubernetes#84057`); the optional Hierarchical Namespace Controller noted that hierarchies are unidimensional while real policies are multidimensional, and was archived in 2025 for lack of maintainers and adopters (`kubernetes/org#5484`).
- **Flat topics (A8: Apache Kafka):** topics stayed flat. KIP-37's multi-tiered namespaces, and the nesting to any depth proposed in its discussion, were never adopted, and no stated reason for not adopting them was found (A8).
- **Unordered key-value sets instead of ordered paths (A8: Graphite 1.1+ tags, Prometheus labels; B7: OpenTelemetry Resource/Attributes/Baggage):** Graphite explicitly added unordered tags for "much more flexibility than the traditional hierarchical layout" (`tags.rst`). Prometheus's reason for unordered labels was not examined (A8); OpenTelemetry's resource SDK specification says only "There is no need to guarantee the order of the attributes" (Terms), with no reason given in the passage read.
- **Removing a level from an ordered path (A3: Apache Pulsar PIP-10):** dropped `cluster` from `tenant/cluster/namespace/topic` because a topic name that included its cluster could not be converted from local to global, and because the path gave "the wrong impression of a hierarchy between a tenant and a cluster" where the relationship is many to many (PIP-10).
- **Decoupling storage paths from partition metadata (C2: Iceberg, C3: DuckLake, C4: Delta Lake, A5: FoundationDB directory layer):** each keeps the authoritative partition values or prefixes outside the literal path: manifests (Iceberg), a SQL catalog (DuckLake), a transaction log (Delta Lake) or a short allocated prefix (FoundationDB). Their stated reasons differ: Iceberg's partitioning "can be updated in an existing table because queries do not reference partition values directly" (C2); DuckLake uses "a standard SQL database for all metadata" to simplify lakehouses, and its partition layout may evolve without rewriting old files (C3); Delta's protocol keeps partition directories only "to follow existing conventions", replaces partitioning by overwriting the table, and redefines layout without rewriting data only through liquid clustering (C4); FoundationDB's indirection keeps keys short and makes renaming a directory fast (A5). Small files and cardinality are handled by separate features, not by the decoupling: Iceberg's `bucket` and `truncate` transforms and compaction, DuckLake's data inlining and file merging, and Delta's partitioning guidance and liquid clustering (C2–C4). Iceberg and DuckLake still write Hive-style paths by default (C2, C3).
- **External labels instead of tenant paths (C9: Thanos):** identifies tenants via external labels rather than per-tenant directory prefixes by default. Its Receive proposal gives each tenant its own TSDB "To prevent data leaking at the database level", and says one bucket for all tenants, rather than a bucket per tenant, "may be enough separation" because each tenant's data are separate objects (C9); neither passage gives a reason for leaving the tenant out of block paths inside a shared bucket; Receive can also take each series' tenant from a configured label that overrides the request's header (C9).

---

## Prior art for the design as a whole

**No single system examined offers all three parts of the maintainer's idea as one feature.** Fluentd, with its Python client library and `fluent-plugin-s3` output (C6), holds a form of each part through separately configured pieces, one of them **Inferred** (indexed tag parts in S3 keys); the differences are recorded in C6 and below. The three parts:

- **(a)** an ordered multi-level scope key (array path or ordered key-value map) set by a producer or client;
- **(b)** optional materialization of those levels into fields or columns; and
- **(c)** a downstream collector turning the ordered levels into Hive-style object-storage partition paths.

Two properties of this specification are not part of this test: a key bound on a handle and overridable on a write, and typed table declarations. Among the matches below, only Fluentd's client binds part of a key on a handle, and a write appends to it rather than overriding it (C6); the engines and table formats (B1–B4, C2, C3) declare typed tables, and Fluentd does not.

**Where was looked:**

- All 24+ comparables surveyed across Groups A, B and C above, including multi-tenant observability stores (Mimir, Loki, Cortex, Thanos, VictoriaMetrics), table formats and query engines (Hive, Spark, Arrow, DuckDB, Iceberg, DuckLake, Delta Lake, Athena, BigQuery, Hudi, Paimon), log/event pipelines to S3 (Fluentd, Fluent Bit, Amazon Data Firehose, Kafka Connect S3, Aiven S3, OpenTelemetry Collector `awss3exporter`, Vector `aws_s3`), client logging/telemetry SDKs (`structlog`, Go `log/slog`, CPython `logging`, OpenTelemetry, Prometheus, Sentry, Logback MDC, Rust `tracing`, Micrometer), and hierarchical key/namespace systems (Pulsar, Cosmos DB, FoundationDB, Kubernetes/HNC, OpenStack Keystone, Elastic data streams, Graphite, Kafka).
- 25 GitHub issue/PR searches across Mimir, Loki, Cortex, Tempo and Kubernetes (`ai_tmp/client-spec-research/30/survey/A-search-log.md`), 4 GitHub PR/issue searches across OpenTelemetry Collector Contrib, Iceberg, DuckDB and CPython, and 13 web searches (`ai_tmp/client-spec-research/30/survey/C-search-log.md` and `ai_tmp/client-spec-research/30/search-log.md`), including targeted searches for ordered key paths / array paths mapped to Hive partitions from an observability/telemetry client library and for "bounded context" used as a runtime scope key.

**Nearest partial matches (the parts each holds are named in its entry):**

- **Fluentd (C6):** a form of (a), (b) and (c) through separate pieces: a producer-set, ordered, delimited `tag` that becomes part of S3 keys (`${tag}`; indexed parts such as `${tag[1]}` are **Inferred** for `fluent-plugin-s3`, C6) and, through filters, optional named record fields. Fluent Bit, a separate agent, indexes tag parts in S3 keys directly (`$TAG[0]`). Its levels are positional and unnamed, and their names in fields or `key=value` segments come from collector configuration (**Inferred**, C6). A client appends to a bound prefix rather than overriding it, and the tag also identifies the event's origin. Beside this specification: no typed table declarations.
- **Amazon Data Firehose dynamic partitioning & Kafka Connect `FieldPartitioner` (C7):** (c) only: record fields -> ordered Hive-style `key=value/` S3 paths; the levels are ordinary record fields rather than a separate scope key set by a producer, so neither (a) nor (b) as defined above.
- **Elastic data streams (B5):** fixed three-part ordered name (`{type}-{dataset}-{namespace}`) mapped into `constant_keyword` fields (present in a document only if supplied or set by `reroute`) and backing index names; fixed at three parts, not arbitrary-depth or Hive object-storage paths.
- **DuckDB / Spark / Arrow / Hive (B1–B4):** ordered partition keys -> Hive-style paths, with path levels read back as columns (B1–B4), optionally on read and on write in DuckDB (B4); storage/query engines rather than an in-process telemetry client.
- **Iceberg / DuckLake (C2, C3):** partition values derived from table columns and kept in metadata, with Hive-style file paths written by default (c, without paths as the source of truth); values come from columns rather than levels being materialized into columns, as in C7, so not (b) as defined above; table formats rather than an in-process telemetry client.

---

## Candidates not examined, or dropped

- **Not examined in depth or unreachable:**
  - **DogStatsD:** `https://docs.datadoghq.com/developers/dogstatsd/` returned only 238 bytes of stripped HTML (client-side rendered shell) and was dropped.
  - **Elastic rendered web docs (`www.elastic.co/docs/...`):** returned fetch errors/near-empty responses; Elastic coverage relies on pinned repository files (`elastic/ecs` `v9.5.0` `schemas/data_stream.yml` and `elastic/elasticsearch` `v9.5.7` `reroute-processor.md`, `keyword.md`); `keyword.md` says a differing value is disallowed, while the error text was not read.
  - **Snowflake / BigQuery fixed-level rationales:** BigQuery's Hive layout rules and `CUSTOM` detection mode are recorded in C5; Snowflake's three-level rationale was not read; BigQuery and Snowflake fixed levels remain brief/not examined for rationale.
  - **InfluxDB (v2 org/bucket, v3 database/table)** and **Snowplow / Segment** pipelines: not fetched; dropped for scope and time.
  - **Kafka KIP-37 mailing-list discussion (`lists.apache.org`):** 13 messages of the `[DISCUSS] KIP-37` thread, the 2015-10-20 KIP meeting mails and a 2016-01-08 status mail were read through the archive's API (the thread page serves only a 2 KB script shell). The remaining messages were not read.
  - **Fields not examined for the brief entries:** every entry in A8, B9 and C9 was examined only for the fields it names; stated why, constraints, costs and dissent, producer identity and whole design were not examined wherever an entry gives none. Among them: Iceberg namespaces (constraints, and the reason behind its free namespace depth), Unity Catalog, Graphite and Prometheus (constraints, costs, whole design, and the reason behind Prometheus's unordered labels), the cloud resource hierarchies, `structlog` (constraints), Logback MDC, Sentry scopes (organisation binding, `environment` placement, and constraints), Rust `tracing`, Micrometer, the Cortex, Mimir and Loki storage paths (constraints, costs, producer identity, whole design), Hudi, Paimon and Amazon S3 prefixes.
  - **OpenStack Nova/Cinder nested-quota post-mortems:** only `openstack/keystone-specs` Juno and Kilo specs were read.
  - **Arrow Dataset & DuckDB in-file-vs-Hive-path read collision:** C++ source files (`discovery.cc`, `scanner.cc`, `multi_file_reader.cpp`) were inspected without locating a concise prose statement of collision precedence; left unverified rather than guessed.
  - **Research 02's Spark `insertInto()` + `partitionBy()` rationale (`apache/spark#13747`):** cited as already recorded in research 02 and not fetched again here.

---

## Follow-ups only a measurement could settle

None of the following is measured here; each would require running an experiment once downstream collector and storage choices are concrete:

1. **Small-file amplification and S3 request rates under multi-level Hive paths:** measure object counts, average Parquet file sizes, and S3 PUT/LIST counts on representative multi-tenant workload traces across 1, 2 and 3+ path levels at realistic level cardinalities (comparing against Delta Lake's 1 GB per-partition rule of thumb and Firehose's active-partition quota, 500 by default and up to 2,500 on request).
2. **Compactor memory, open-file count and compaction write amplification:** measure peak open writers and compaction cost in the collector and object-storage compactor (`rough_ideas.md` L39–L40) as the product of active level cardinalities scales over a 5–15 minute publish window (`rough_ideas.md` L5).
3. **Query scan latency and planning cost (Hive paths vs metadata-tracked layouts):** measure DuckDB and/or Iceberg/DuckLake query planning and scan times on synthetic multi-level tables for prefix queries, non-prefix queries (skipping level 1), and post-evolution queries where an earlier level was added, renamed or reordered.
4. **Hot-path serialization, allocation and slot-equality cost in the client:** measure write-path latency (p99) and memory overhead in `libtransect` when comparing a single `Option<String>` tenant against a variable-length ordered path or ordered key-value map on every write and every keyed-state slot lookup (`shares_slot_with`).

---

## Fit

This section and the two after it were written after key moment 1. They cite the sections above by identifier (`A1`–`C9`, `Terms`) rather than quote them again. Under `.scratch/client-spec/CONTEXT.md`, a comparable **justifies** only with a reason its own authors stated and an argument that the reason fits this client; otherwise it **informs**. As settled in ticket 15 (recorded in research 21 and 31), the stated reason itself must fit without depending on an **Inferred** step; any fit resting on an **Inferred** step or on an undecided downstream choice only **informs**. No design or name is recommended here.

### The constraints of this client

Taken from `docs/specs/transect-client.allium` at commit `bf6deef`, `.scratch/client-spec/CONTEXT.md`, and `rough_ideas.md`. Every leaning is marked as a leaning, not a decision.

- **K1. Bound on a handle, overridable on a write.** `ClientHandle` "scopes a tenant binding and holds no rows" (`docs/specs/transect-client.allium` L211); `InheritedConfluenceCarriesState` copies `handle.tenant` to a forked child's open handles (`docs/specs/transect-client.allium` L578-L579); `AcceptRow` and `AcceptRowOnFakeCore` resolve `let bound = tenant ?? handle.tenant` (`docs/specs/transect-client.allium` L694, L729).
- **K2. Writes and handle opens never fail and never block.** `NeverFailsNeverBlocks` guarantees that opening a handle, closing one and writing never fail and never block (`docs/specs/transect-client.allium` L1233-L1236). Declaring a table fails loudly (`LoudFailure`).
- **K3. Typed table declarations and keyed-state slots.** Columns are typed, required or optional, and known by name without ids (`TableDefinition`, `ColumnDefinition`). A keyed-state slot is "one key of a keyed state table, within one tenant marking" (`docs/specs/transect-client.allium` L56-L57; `shares_slot_with` L357-L361).
- **K4. Excludes boundary and hand-over seam.** Under `Excludes`: "The collector's internals, publishing, projection and object storage." (`docs/specs/transect-client.allium` L40). The local databases' on-disk form is private to the client (`PrivateOnDiskForm`, `docs/specs/transect-client.allium` L1290-L1292). Towards the collector, rows and table definitions leave the client only through `surface HandOver`, which faces the collector (`run.id`, `last_position`, table definitions, row `position`, `observed_time`, `attribution`, `tenant`, `values`; `docs/specs/transect-client.allium` L1307-L1328); the hand-over's wire form is open question 15 (settled: push). In a run on the fake core, `surface FakeCoreRecords` exposes each recorded write's table namespace and name, values, outcome, attribution, tenant and `tenant_dropped` to test code (`docs/specs/transect-client.allium` L1471-L1483). The client also reports on itself to the host, through the diagnostics snapshot and the host's logs "and through nothing else" (`TwoChannels`, `docs/specs/transect-client.allium` L1370-L1372): `surface RunDiagnostics` exposes each table's `unattributed` and `tenant_dropped` counters (L1394-L1395), and `surface HostLog` its log records (L1407).
- **K5. Per-tenant segmentation cost.** The brief names "**Per-tenant segmentation** of runtime data on a platform, where sending data to the wrong consumer is costly." (`rough_ideas.md` L15). Today `OnlyAttributedRowsCarryATenant` and `TenantFreeTablesStoreNoTenant` govern row attribution (`docs/specs/transect-client.allium` L1071-L1081), and an `unattributed` row is "kept and never given to any tenant." (`docs/project/glossary.md` L35).
- **K6. One behaviour for Rust and Python.** "One behaviour for Rust and Python." (`.scratch/client-spec/CONTEXT.md` L29, standing guidance).
- **K7. Leanings, not decisions.** DuckDB as a possible storage engine for the local databases; an ephemeral cloud container such as a Kubernetes worker pod (GKE named as an example) as the usual host (`CONTEXT.md`, "Leanings, not decisions").
- **K8. Standing guidance.** Prefer coordination-free or low-coordination solutions; keep the MVP simple without closing off later options; follow existing practice rather than invent (`CONTEXT.md`, "Standing guidance from the maintainer").

### Fit of each comparable

Every comparable below is weighed against the three differences the ticket names: (1) a key bound on a handle and overridable on a write (K1), (2) a write that never fails and never blocks (K2), and (3) a collector and object store the specification excludes (K4). Every storage-path comparable (B1–B4 and C1–C9) sits behind `Excludes` (K4), and each entry states what, if anything, reaches the client through `surface HandOver`.

- **A1. Grafana Mimir, Grafana Loki and Cortex.**
  - *Holds:* multi-tenant isolation where tenant separation matters (K5); opaque tenant strings (Cortex "doesn't make any assumptions on its format/content", A1) with no central tenant catalog (K8).
  - *Does not hold:* the tenant is one per HTTP request (ingestion targets a single tenant, A1), set in the sender's remote-write configuration or injected by an authenticating reverse proxy outside the producer (Mimir's guide asks for the proxy, A1), whereas here application code binds a tenant on a handle or names one on a write, and `surface HandOver` carries a tenant on each row (K1, K4); the docs call some tenant IDs "not supported" (Cortex) or not valid (Mimir), and whether and how a write naming one is refused was not examined here (K2); storage layout (`<tenant>/`, stated for Loki and Cortex, read in Mimir's code) sits behind `Excludes` (K4).
  - *Use:* **informs.** Mimir's stated reason for forbidding `.` and `..` is only "For security reasons"; that the rule protects object-storage paths is **Inferred** (A1). Cortex's stated reason for query-side `|` federation (queries that span departments kept as separate tenants) concerns querying, not storage. Both concern servers downstream of the collector, outside this specification (K4). Whether path-safety rules ever reach this client depends on whether the collector interpolates scope strings into paths without escaping (**Inferred** step across K4).
- **A2. Kubernetes namespaces and HNC.**
  - *Holds:* illustrates the tension between flat isolation scopes and multi-dimensional ownership/environment grouping (K5).
  - *Does not hold:* cluster control-plane API with synchronous validation and RBAC propagation rather than an in-process write-only client with handle binding/override (K1, K2); no collector or object storage (K4).
  - *Use:* **informs.** HNC's stated reason that hierarchies are unidimensional while real-world policies are multidimensional, and `liggitt`'s statement that nesting namespaces would restructure the entire API, concern Kubernetes's API and policy propagation; applying them to a per-row scope key in Transect is **Inferred**.
- **A3. Apache Pulsar (PIP-10, PIP-11).**
  - *Holds:* illustrates the cost of baking a mutable operational dimension (`cluster`) into an ordered identifier path and renaming/removing a level later.
  - *Does not hold:* distributed broker with operator-provisioned topics; clients address topics by URI rather than binding a scope key on a handle and overriding per write (K1); whether a Pulsar client's publish can be refused or block was not examined, since A3 read only PIP-10 and PIP-11 (K2); no collector/object-store hand-over (K4).
  - *Use:* **informs.** PIP-10's stated reasons (a local topic cannot become global when `cluster` is in its name; the path creates a false hierarchy for a many-to-many relationship) fit this client only if application developers choose a mutable or non-hierarchical attribute as a path level (**Inferred** step).
- **A4. Azure Cosmos DB hierarchical partition keys.**
  - *Holds:* ordered multi-level key (up to 3 levels) supporting multi-tenant isolation and prefix-scoped queries.
  - *Does not hold:* distributed NoSQL database whose partition key is fixed immutably at container creation, whose service answers a supplied partition key value that does not match the document's with HTTP 400 (`troubleshoot-bad-request`, "Wrong partition key value", shown for a single-path key), and whose .NET SDK encodes a level missing from an item as `Undefined` (`PartitionKeyBuilder.cs`, `ContainerCore.Items.cs` at `a2d8bbfa`, A4). Whether the service accepts such an item for every operation and SDK is **Unverified** (K2). It has no handle-bound override (K1). Its 20 GB logical-partition limit, its 50 GB physical-partition split and its 10,000 RU/s throughput limits belong to Cosmos DB's storage engine, behind `Excludes` here (K4).
  - *Use:* **informs.** Microsoft's stated reasons (scaling past 20 GB / 10,000 RU/s per logical partition and routing prefix queries) are storage-engine reasons tied to Cosmos DB's partition model (K4); applying its cardinality and immutability warnings to a downstream lakehouse is **Inferred**.
- **A5. FoundationDB tuple layer, subspaces and directory layer.**
  - *Holds:* ordered string-tuple paths of free depth; shows how indirection separates logical hierarchy from physical storage prefixes.
  - *Does not hold:* transactional KV database requiring database coordination and a high-contention allocator to open/create directories (conflicts with K2 never-blocking writes and K8 coordination-free guidance); no handle-bound override (K1); physical key layout sits behind `Excludes` (K4).
  - *Use:* **informs.** Its stated reasons for directory indirection (keeping keys short and making directory renames/moves fast without rewriting keys) apply to physical storage layout behind `Excludes` (K4) and reach this client only via an **Inferred** step about downstream layout evolution.
- **A6. VictoriaMetrics cluster multitenancy.**
  - *Holds:* fixed two-level tenant key (`accountID:projectID`); on its `multitenant` endpoints and non-HTTP protocols each series may name its own tenant through `vm_account_id`/`vm_project_id` labels (each missing or invalid level defaulting to `0` independently, unless operator relabeling sets it), so one connection carries mixed tenants.
  - *Does not hold:* HTTP ingestion server that creates a tenant on its first data point and expects auth tokens, tenant names, limits and accounting to live in a separate relational database managed by a service in front of the cluster (A6); numeric 32-bit IDs only; no stated rationale for choosing integers or two levels; no tenant bound on a connection that a series' labels then override, since labels are read only on the `multitenant` endpoints and non-HTTP protocols, after operator relabeling, and a missing or invalid level becomes `0` independently of the other (K1); whether a write can be refused was not examined; A6 records only that a missing or invalid tenant label sets that level to `0` independently (K2); storage sits behind `Excludes` (K4).
  - *Use:* **informs.** Its stated reason for label-based multitenancy (ingesting mixed tenants over one URL) resembles a write naming its own tenant on a shared connection, with no bound tenant to override, and fits this client only by analogy (**Inferred** step), since Transect already allows several handles and a tenant named on a write without HTTP routing.
- **A7. OpenStack Keystone hierarchical multitenancy.**
  - *Holds:* multi-level organizational trees (domain -> nested projects).
  - *Does not hold:* relational IAM control plane with coordinated project creation, fixed initial parents and synchronous auth checks (not K1, K2, K4 or K8).
  - *Use:* **informs.** Its stated reason (managing departmental subprojects and quotas in private clouds) is an IAM control-plane reason; transfer to a telemetry write scope is **Inferred**.
- **A8. Iceberg namespaces, Unity Catalog, Graphite/Prometheus, Kafka KIP-37, cloud hierarchies, Honeycomb.**
  - *Holds:* show the spread of multi-level arrays (Iceberg), fixed tiers (Unity Catalog, Honeycomb), positional dotted paths vs unordered sets (Graphite vs Prometheus), and un-adopted hierarchical topics (Kafka KIP-37).
  - *Does not hold:* none has an in-process handle binding with per-write override and never-failing writes (K1, K2); Honeycomb's API server rejects events sent with a disabled or invalid key (K2, at ingest); catalog/topic/control-plane layouts sit behind `Excludes` (K4); brief entries have unexamined fields.
  - *Use:* **informs.** Graphite's stated reason for adding tags ("much more flexibility than the traditional hierarchical layout"), Iceberg PR `#14448`'s stated reason for configurable separators (`%1F` rejected by Servlet spec), Jay Kreps's KIP-37 argument against tying on-disk layout to logical directory hierarchy, and Honeycomb's 2022 announcement reason for environments (easing structuring/segmenting data and querying across an environment or within a service) all depend on **Inferred** steps to reach this client's hand-over or collector.
- **B1. Apache Hive partition columns.**
  - *Holds:* typed tables where ordered partition columns appear as columns on read and forbid colliding with data column names (`COLUMN_REPEATED_IN_PARTITIONING_COLS`).
  - *Does not hold:* sits behind `Excludes` (K4) as a SQL warehouse with a central Metastore and compile-time DDL/DML failures (not K1 or K2). What reaches the client through `surface HandOver`: only if this client's scope levels are materialized into columns that share a namespace with declared columns (which is undecided; open question 20).
  - *Use:* **informs.** Hive's stated reason that partition column order is significant because it translates to directory nesting (`ds=.../dept=...`) sits behind `Excludes` (K4) and reaches this client only if the collector uses Hive directory layout driven by hand-over level order (**Inferred**).
- **B2. Apache Spark partition discovery and overlapping columns.**
  - *Holds:* turns Hive path levels into columns and resolves a path-column vs data-column name clash.
  - *Does not hold:* batch query engine sitting behind `Excludes` (K4); no handle-bound key with override or never-failing in-process writes (K1, K2). What reaches the client through `surface HandOver`: only if a downstream collector writes both Hive paths and in-file columns of the same name, or if type inference mis-types string scope values.
  - *Use:* **informs.** PR `#16030`'s stated reason (fixing a logical-vs-physical layer type mismatch in `HadoopFsRelation` and `VectorizedParquetRecordReader`) is specific to Spark's internal reader layers behind `Excludes` (K4).
- **B3. Apache Arrow Dataset partitioning.**
  - *Holds:* contrasts positional paths (`DirectoryPartitioning`, reader-named) with self-describing named maps (`HivePartitioning`, path-named).
  - *Does not hold:* file/dataset I/O library sitting behind `Excludes` (K4); no handle-bound key or never-failing writes (K1, K2); no stated rationale found for offering both modes. What reaches the client through `surface HandOver`: nothing directly; which layout a collector writes is chosen behind `Excludes`, and the level names a Hive layout needs could come from what crosses `surface HandOver` or from collector configuration (**Inferred**; compare C6, where they come from collector configuration).
  - *Use:* **informs.** No stated rationale was found; informs the trade-off between positional array paths and named key maps only by design contrast.
- **B4. DuckDB Hive partitioning and `PARTITION_BY` (a leaning, K7).**
  - *Holds:* embedded engine (a leaning for local databases, K7, though local databases' on-disk form is private, K4); optional column materialization on read (`hive_partitioning`) and write (`WRITE_PARTITION_COLUMNS`, default `false`).
  - *Does not hold:* SQL `COPY TO` fails on invalid options (not K2); no handle-bound override (K1); both the local databases' format and downstream object-storage writes sit outside the specification (`PrivateOnDiskForm`, `Excludes`, K4). What reaches the client through `surface HandOver`: nothing directly; only if a downstream collector uses DuckDB `COPY ... PARTITION_BY` over hand-over fields.
  - *Use:* **informs.** `Mytherin`'s stated reason for defaulting `WRITE_PARTITION_COLUMNS` to `false` ("given that that's the behavior other systems have") and `ykskb`'s duplicate-column fix concern DuckDB's `COPY TO` behind `Excludes` (K4) and the DuckDB leaning (K7).
- **B5. Elastic data streams and `data_stream.*` fields.**
  - *Holds:* maps ordered scope/source parts into typed fields (`constant_keyword`, present in a document only if supplied or set by `reroute`, B5) and routes storage destinations from them.
  - *Does not hold:* fixed three-part scheme (`type`, `dataset`, `namespace`) in an Elasticsearch ingest pipeline (behind `Excludes`, K4); no client handle binding/override (K1) or never-failing in-process write contract (K2). What reaches the client: only the concept of mapping scope parts as `constant_keyword` fields (present in a document only if supplied or set by `reroute`).
  - *Use:* **informs.** Its stated reason for the `reroute` processor (dynamically directing documents based on content or metadata) is an ingest-server routing reason behind `Excludes` (K4; **Inferred** step to this client).
- **B6. Prometheus label collisions.**
  - *Holds:* concrete collision policies (`exported_` rename vs precedence) when system-attached and producer-supplied keys meet in one namespace.
  - *Does not hold:* flat pull-based metrics scraper with no typed columns, no ordered levels, and no handle-bound override (K1, K3); server-side scrape relabelling sits behind `Excludes` (K4); K2 was not examined for it, since B6 read the server's scrape configuration and no client library.
  - *Use:* **informs.** Its stated reasons for `honor_labels` (federation and Pushgateway) concern proxied scrapes, not an in-process client's table columns (**Inferred** step to open question 20).
- **B7. OpenTelemetry Resource, Instrumentation Scope, Baggage and `service.*`.**
  - *Holds:* in-process telemetry SDK across Rust and Python (K6) whose specification forbids unhandled exceptions at run time, the never-fail half of K2 (B7); separates producer identity (`Resource`, `Instrumentation Scope`) from request-scoped `Baggage` and per-event attributes, just as `surface HandOver` currently separates `attribution`/`tenant` from `row.values` (K4).
  - *Does not hold:* no typed table declarations or keyed-state slots (K3); attributes and `Baggage` are unordered maps rather than ordered paths; `Baggage` does not auto-attach to signals and has no handle-bound per-write table-scope rule (K1); Prometheus flattening (`otel_scope_*`) sits in an exporter (K4); the never-block half of K2 is not promised: `OnStart` runs synchronously on the thread that started the span and `OnEnd` within `Span.End()`, and each "should not block" (B7), a recommendation rather than a guarantee; `Export` may block without a deadline when it writes synchronously through an API that cannot cancel a blocked write (B7), which reaches the caller only where a processor calls it on the caller's thread, such as one that exports each span as soon as it is finished (**Inferred**); a background writer blocked by its store is not what K2 covers here either (K2; open question 26).
  - *Use:* **informs.** The Resource SDK's stated reason (decoupling resource discovery from exporters) concerns SDK/exporter architecture rather than ordered scope levels (**Inferred** step).
- **B8. Grafana Loki stream labels, structured metadata and tenant.**
  - *Holds:* explicitly separates low-cardinality indexed routing dimensions from high-cardinality unindexed metadata and keeps the tenant outside stream labels.
  - *Does not hold:* log-aggregation backend behind `Excludes` (K4); no handle-bound override (K1) or typed table declarations (K3); whether a push can be refused was not examined here; ticket 31's C5 quotes Loki's 401 for a request without `X-Scope-OrgID` when `auth_enabled: true`, and its 400 for a push naming more than one tenant (K2).
  - *Use:* **informs.** Loki's stated reason for structured metadata (high-cardinality metadata degrades index performance if indexed as labels) concerns Loki's log index behind `Excludes` (K4) and informs downstream storage/partitioning cardinality only via an **Inferred** step.
- **B9. Client-side bound context (`structlog`, Go `log/slog`, CPython `logging`, brief: Logback MDC, Sentry, `tracing`, Micrometer).**
  - *Holds:* closest match to K1—in-process libraries binding context onto a logger/handle/scope that each call adds to (`structlog` is explicitly named in `rough_ideas.md` L42, and a `structlog` call copies the bound context and adds its keyword arguments to the copy, replacing same-named keys, B9); `log/slog`'s `Logger` methods return no `error` and discard a handler's error, so a caller receives no returned error, though a panic in a handler is not recovered there (matching the never-fails half of K2 only for returned errors, B9). Go `log/slog`'s `WithGroup` binds an ordered path of group names on a logger.
  - *Does not hold:* none declares typed tables or keyed-state slots (K3); none has K1's per-table rule, under which a handle's binding is not applied to a tenant-free table and a tenant a write names for one is dropped, counted and logged (K1; `docs/specs/transect-client.allium` L684-L685, L697); a `structlog` call's keyword arguments are added key by key to the bound context, whereas a write here resolves one tenant, its own or its handle's (`tenant ?? handle.tenant`, K1); `WithGroup` only appends a group to a derived logger, and no call replaces a bound group path (**Inferred** from the API read; K1); `log/slog`'s built-in handlers write each record synchronously under a lock (B9), so a call waits on its writer (the never-blocks half of K2); whether `log/slog` or Sentry fail or override on a duplicate key was not examined (B9); `structlog`'s constraints, K2 among them, were not examined (B9; "Candidates not examined, or dropped"); CPython `logging` raises `KeyError` on an `extra` name clash (violates K2); none maps bound context to downstream Hive-style storage paths (K4); brief entries have unexamined fields.
  - *Use:* **informs.** Go `log/slog`'s stated reason for `WithGroup` (qualifying each subsystem's keys to avoid duplicate attribute keys) fits only if scope levels and table columns share one flat key namespace (**Inferred** step, undecided under open question 20). `structlog`'s stated reason (logging events in a context of key-value pairs rather than prose) informs handle-bound context ergonomically but does not address ordered levels, keyed slots or downstream storage paths.
- **C1. Hive-style directory layout.**
  - *Holds:* the exact target layout named in the maintainer's note ("Hive format in object storage").
  - *Does not hold:* sits entirely behind `Excludes` (K4); batch warehouse with Metastore and write-time limits that fail queries (not K1, K2 or K3). What reaches the client through `surface HandOver`: if the collector writes literal Hive directories from the hand-over's scope levels, level order, level names, character restrictions (`/` and `..`), and level cardinality flow across `surface HandOver` into directory structure and file counts.
  - *Use:* **informs.** Hive's stated constraints on directory name length and reserved path characters (`/` and `..`) sit behind `Excludes` (K4) and reach this client only if the collector uses raw scope values as path segments (**Inferred**).
- **C2. Apache Iceberg.**
  - *Holds:* named in the maintainer's note; writes Hive-style paths by default while tracking partition tuples in metadata so partitioning can evolve without rewriting old files.
  - *Does not hold:* sits entirely behind `Excludes` (K4); no handle-bound key or never-failing in-process writes (K1, K2). What reaches the client through `surface HandOver`: only that Iceberg derives partition values from table columns via transforms (such as `bucket` or `truncate`), meaning a collector publishing to Iceberg would read scope values from the hand-over (as columns or metadata) without needing the client to fix a storage layout.
  - *Use:* **informs.** Iceberg's stated reasons for hidden partitioning, partition evolution, and `ObjectStoreLocationProvider` (S3 prefix throttling under traditional Hive layouts; AWS no longer advises randomizing prefixes, but still describes per-prefix scaling, C2) are downstream table-format reasons behind `Excludes` (K4).
- **C3. DuckLake.**
  - *Holds:* named in the maintainer's note; writes Hive-style paths by default (`hive_file_pattern`) while keeping authoritative partition metadata in a SQL catalog and handling small writes via data inlining.
  - *Does not hold:* sits entirely behind `Excludes` (K4); requires a SQL catalog database; no handle-bound key or never-failing client writes (K1, K2). What reaches the client through `surface HandOver`: same as C2—a collector publishing to DuckLake receives table definitions and rows from `surface HandOver` and manages partitioning downstream.
  - *Use:* **informs.** Its stated reasons (simplifying lakehouses with a SQL metadata catalog, evolving partitioning, inlining small changesets) belong to the downstream store behind `Excludes` (K4).
- **C4. Delta Lake.**
  - *Holds:* lakehouse format whose protocol treats Hive directories as non-authoritative convention and warns against high-cardinality or < 1 GB partitions.
  - *Does not hold:* sits entirely behind `Excludes` (K4); no client handle binding or never-failing write API (K1, K2). What reaches the client through `surface HandOver`: none directly; informs downstream partitioning risks if scope levels have high cardinality or small per-partition volume.
  - *Use:* **informs.** Delta's stated cardinality/size rules and liquid-clustering rationale are downstream lakehouse reasons behind `Excludes` (K4).
- **C5. Amazon Athena partition projection and BigQuery external Hive tables.**
  - *Holds:* show query-side costs of raw Hive paths without Iceberg/DuckLake/Delta manifests.
  - *Does not hold:* serverless query engines behind `Excludes` (K4); no client write path (K1, K2). What reaches the client through `surface HandOver`: none directly.
  - *Use:* **informs.** Athena's stated reason (avoiding slow Glue Data Catalog lookups on highly partitioned tables) sits behind `Excludes` (K4).
- **C6. Fluentd and Fluent Bit.**
  - *Holds:* closest end-to-end analogy to a producer-set ordered delimited key (`tag`) reaching optional record fields and S3 object keys; `fluent-logger-python` binds a tag prefix on a sender handle (`FluentSender('app')`).
  - *Does not hold:* sits largely behind `Excludes` (K4) as out-of-process log forwarding agents; per-write `emit('follow', ...)` appends to the bound prefix rather than overriding it (unlike K1); levels are unnamed/positional; no typed table declarations or keyed-state slots (K3); `fluent-logger-python`'s synchronous `FluentSender` sends under a lock over a socket (3-second default timeout) and returns `False` on a send error rather than raising, but re-raises a packet-building error when `forward_packet_error=False` (C6), while its asynchronous sender avoids blocking on a full queue only with `queue_circular`, which discards the oldest event (C6; unlike K2, where a write returns nothing and never blocks); no stated rationale was found for exposing tag parts as S3 key parts; `fluent-plugin-s3`'s README warns of unexpectedly high S3 costs, which the issue it links traces to one S3 `HEAD` request per earlier file in a time slice before each upload, to find a free object name (C6), while that high-cardinality chunk keys multiply chunks and objects is **Inferred** (C6). What reaches the client through `surface HandOver`: illustrates the seam between a producer-supplied ordered key and collector-configured field/path mapping.
  - *Use:* **informs.** No stated rationale was found in the pages read for mapping tag parts to S3 keys, so it cannot justify.
- **C7. Amazon Data Firehose dynamic partitioning and Kafka Connect S3 (`FieldPartitioner`).**
  - *Holds:* downstream streaming sinks writing ordered Hive-style `key=value/` S3 paths from record fields.
  - *Does not hold:* sit entirely behind `Excludes` (K4); `FieldPartitioner` throws `DataException` on a missing field (unlike K2); Firehose routes records past its active-partition quota (500 default, up to 2,500 on request) to an error prefix; neither has handle-bound scope binding/override separate from record fields (K1). What reaches the client through `surface HandOver`: none directly; Firehose counts as active each partition held in its delivery buffer until its object is delivered, and longer while delivery fails (`buffering.html`), so its quota bounds the partitions active at once. A partition stays active from its first record until its object is delivered, when its buffer meets the size limit or the time interval, and longer while delivery fails. The quota is not a count of distinct prefixes per interval, and is unrelated to the brief's publication cadence of 5 to 15 minutes (`rough_ideas.md` L5).
  - *Use:* **informs.** Firehose's stated reasons (minimizing data scanned, optimizing query cost, granular access) belong to downstream S3 analytics behind `Excludes` (K4).
- **C8. OpenTelemetry Collector `awss3exporter` and Vector `aws_s3`.**
  - *Holds:* collector-side S3 exporters routing batches by a producer-set attribute or field template.
  - *Does not hold:* sit behind `Excludes` (K4); no handle-bound per-write scope override (K1) or typed table declarations (K3); both run in a collector or agent, not on a host application's write path, and whether their own intake can refuse or block was not examined (K2); `awss3exporter` treats the attribute value as one opaque prefix rather than named ordered levels. What reaches the client through `surface HandOver`: shows a collector can build multi-segment S3 prefixes from metadata handed over by the client without the client knowing S3 layout.
  - *Use:* **informs.** The `awss3exporter` README's stated purpose (consistent base-path structure with dynamic routing to subdirectories) sits behind `Excludes` (K4).
- **C9. Per-tenant block paths (Mimir, Cortex, Loki, Thanos) and brief storage comparables (Hudi, Paimon, S3 prefixes).**
  - *Holds:* show two downstream models—per-tenant top-level object prefixes (stated for Loki and Cortex, read in Mimir's code) versus shared bucket layout with external labels (Thanos)—plus S3's per-prefix throughput scaling (3,500 PUT / 11,000 GET). Thanos Receive takes a tenant per request (header, else a default), which a configured series label overrides per series (C9). That is the closest server-side form of K1's binding and override found.
  - *Does not hold:* all sit entirely behind `Excludes` (K4); none has handle-bound override or never-failing in-process typed-table writes (K1, K2, K3); in Thanos Receive, an invalid split-tenant label fails the request (`errValidation`; K2); brief entries have unexamined fields. What reaches the client through `surface HandOver`: none directly; informs downstream collector/compactor design behind `Excludes`.
  - *Use:* **informs.** Every stated reason here (Cortex's stated per-tenant block isolation and compaction, Thanos per-tenant TSDB isolation and single-bucket separation, Paimon partition pruning, S3 prefix throughput) is a storage/collector reason behind `Excludes` (K4), and no stated rationale was found for Receive's split-tenant label.

**Summary of Fit verdicts:** No comparable **justifies** adopting or rejecting an ordered multi-level key path in place of a single tenant. Every storage-path and table-format comparable (B1–B4, C1–C9) sits behind `Excludes` (`docs/specs/transect-client.allium` L40), so its authors' stated reasons reach this client only through undecided downstream collector and storage choices (**Inferred** steps). Every scope-key and client-context comparable (A1–A8, B5–B9) either lacks this client's combination of handle-bound overridable scope, never-failing writes and typed keyed-state tables, or lacks a stated rationale matching this client without an **Inferred** step. All comparables therefore **inform**.

---

## What would change here

Replacing the single optional opaque `tenant: String?` in `docs/specs/transect-client.allium` (at commit `bf6deef`) with a scope key of several ordered levels (an array path or an ordered key-value map) touches every place in the specification and brief that assumes tenancy is one optional string. Each site below records what the specification would have to define; no wording or design is proposed.

1. **`TableDefinition.tenant_scope`, `TenantScope`, `DeclareTable` and `DeclaredTablesStateTheirTenantScope`** (`docs/specs/transect-client.allium` L99, L127, L444-L467, L1138-L1141). Today a table declares a binary `TenantScope` (`tenant_scoped | tenant_free`), and omitting it fails loudly. With multiple ordered levels, the specification would have to define:
   - whether a table declaration remains binary (scoped vs scope-free, accepting any ordered key shape at write time) or declares an expected schema of levels (level names, fixed vs variable depth, required vs optional levels, or ordering);
   - what makes a declaration invalid and refused loudly by `DeclareTable` (e.g., empty level names, duplicate level names, collisions with declared column names if levels can become columns, or invalid level ordering);
   - what makes two declarations identical in `RedeclareIdenticalTable` (e.g., whether reordered level names conflict).
2. **`Attribution` and the two tenant invariants (`OnlyAttributedRowsCarryATenant`, `TenantFreeTablesStoreNoTenant`)** (`docs/specs/transect-client.allium` L131-L134, L1070-L1081). Today `Attribution` has three mutually exclusive values (`attributed | unattributed | untenanted`) tied to `row.tenant != null` vs `null`. With multiple ordered levels, the specification would have to define:
   - what an empty path/map counts as (absent/`unattributed`, or a valid zero-level root scope);
   - how a *partial* binding (some levels supplied and others absent, or fewer levels than a table expects) is represented in `Attribution`—whether it is `attributed`, `unattributed`, or a new partial state;
   - what `OnlyAttributedRowsCarryATenant` and `TenantFreeTablesStoreNoTenant` assert over a list or ordered map rather than a nullable string.
3. **`ClientHandle` binding, `OpenClientHandle`, `ForkCopiesConfluence` with `InheritedConfluenceCarriesState`, and write override (`AcceptRow`, `AcceptRowOnFakeCore`)** (`docs/specs/transect-client.allium` L210-L216, L559-L580, L584-L588, L684-L754). Today `ClientHandle.tenant: String?` holds one optional string, `InheritedConfluenceCarriesState` copies `handle.tenant` to a forked child's open handles, and a write resolves `let bound = tenant ?? handle.tenant`. With multiple ordered levels, the specification would have to define:
   - what a write-time override does against a handle's bound levels: replace the entire path/map atomically, merge/override by level key (if an ordered map), append deeper levels onto a handle's prefix (as Fluentd's client does, C6), or allow unsetting/clearing a bound level;
   - if merging or appending is allowed, what order the resulting levels take when a write introduces new keys or overrides an earlier key;
   - whether a handle itself can derive nested child handles (refining a prefix) and what `InheritedConfluenceCarriesState` copies for every open handle;
   - how invalid level shapes supplied at write time behave under `NeverFailsNeverBlocks` (K2: refused and counted as `rejected_invalid`, coerced/dropped, or accepted opaque), and what an invalid shape supplied at handle-open time does, where `OpenClientHandle` names no table and applies whether or not a run is in force (`docs/specs/transect-client.allium` L584-L588), so no per-run, per-table counter such as `rejected_invalid` exists to count it.
4. **Slot identity and `shares_slot_with` on keyed state tables** (`docs/specs/transect-client.allium` L56-L57, L355-L361). Today a slot is "one key of a keyed state table, within one tenant marking", and `shares_slot_with` compares `attribution = other.attribution and (attribution != attributed or tenant = other.tenant)`. With multiple ordered levels, the specification would have to define:
   - exact equality semantics for two multi-level keys: whether `[("org", "a"), ("env", "prod")]` and `[("env", "prod"), ("org", "a")]` share a slot or are distinct slots (testing whether order is part of identity or only serialization);
   - whether a prefix `[("org", "a")]` and a fuller path `[("org", "a"), ("env", "prod")]` are distinct slots (never overwriting each other);
   - how missing/empty level values compare and how unattributed or partially attributed rows group into slots.
5. **Dropped tenant, `TableCounters.tenant_dropped`, `TableCounters.unattributed`, `FailureKind.tenant_dropped`, `RunDiagnostics`, `HostLog` and open questions 22 and 33** (`docs/specs/transect-client.allium` L148, L299-L300, L340, L388, L697, L716-L721, L1394-L1395, L1418-L1440, L1506, L1517). Today `drops_tenant` fires when `not table.is_tenant_scoped and tenant != null`, incrementing `tenant_dropped` and logging a `FailureKind.tenant_dropped` episode (at `WARNING`, pending open question 33), while `unattributed` counts scoped writes with `bound = null`. With multiple ordered levels, the specification would have to define:
   - whether a write supplying an empty path/map to a scope-free table triggers a drop;
   - if a table declares expected levels, what happens when a write supplies *extra* undeclared levels (dropped and counted, or whole row refused as invalid) or *fewer* levels than declared (counted under `unattributed`, kept as partial, or refused);
   - whether levels bound on a handle, not named by the write, that do not match a table's declared levels are treated as today's handle tenant on a tenant-free table, which is not applied and not counted (`drops_tenant` tests only the write's own `tenant`, `docs/specs/transect-client.allium` L697, L732), or as the write's own levels are;
   - whether `tenant_dropped` (a counter, a `FailureKind` and a logged episode) and `unattributed` (a counter only, not logged until open question 22 is decided; `docs/specs/transect-client.allium` L148, L1506) stay single counters or split if partial/extra-level mismatches are distinct outcomes; at what level a dropped level would be logged (open question 33 asks this for a dropped tenant), and whether an unattributed or partial row is logged at all (open question 22). Each counter is also exposed on `surface RunDiagnostics` (L1394-L1395) and checked against the rows by `CountersMatchTheRows` (L1090-L1097).
6. **`surface HandOver`, `surface FakeCoreRecords` and optional column translation** (`docs/specs/transect-client.allium` L61-L63, L1307-L1328, L1352-L1354, L1471-L1483). Today `HandOver` exposes `c.table.definition.tenant_scope` per table and `row.attribution`, `row.tenant` beside `row.values`; `FakeCoreRecords` exposes `write.attribution`, `write.tenant` and `write.tenant_dropped`; and `ValuesPerDeclaredColumn` promises "A row's values are one per declared column, or absent for an optional column the write did not supply." With multiple ordered levels, the specification would have to define:
   - how the ordered sequence of levels (values only, or ordered `(key, value)` pairs) and any per-table level declaration cross `surface HandOver` and `surface FakeCoreRecords`;
   - where optional translation of scope levels into additional fields or columns happens: if strictly in the collector/store (behind `Excludes`), `row.values` and `ValuesPerDeclaredColumn` stay untouched and the specification only carries the scope key beside `row.values`; if inside the client, the specification would have to define how synthesized level columns interact with `TableDefinition.columns`, `fits(definition, values)`, `size_of(values)`, and column-name collisions (open question 20).
7. **Per-tenant segmentation in the brief** (`rough_ideas.md` L15, L41, L45, L62, L74). Today the brief describes "Shared files with a tenant column" and an optional projection service writing tenant-specific files where "sending data to the wrong consumer is costly." With multiple ordered levels, downstream design (outside the client specification, `Excludes` L40) would have to define:
   - which level or prefix defines a security/isolation boundary for projection and access control (compare Cosmos DB's full-path-only permissions, A4, and HNC's unidimensionality trade-off when ownership and environment are orthogonal, A2);
   - what happens to rows with missing, partial, or differently ordered levels so that none reaches the wrong consumer; the brief lists "Required at bind time; validated against an allow-list; quarantined at projection" as options for a wrong or missing tenant (`rough_ideas.md` L62), and leaves what happens to rows with a missing tenant to its tenant-projection prototype (`rough_ideas.md` L74).

---

## What the findings bear on in the specification

This section reports what the evidence bears on for the five open questions named in the ticket (checked against `docs/specs/transect-client.allium` at commit `bf6deef`). It resolves none of them and recommends no design and no name.

### Open question 2: accepted tenant identifiers, host-supplied set, and empty identifier

Gist at `bf6deef` (`docs/specs/transect-client.allium` L1491): whether the client accepts any non-empty tenant identifier or checks a host-supplied set, and whether an empty identifier counts as no tenant.

- **What the evidence bears on:**
  - *Path- and URL-safety constraints:* systems restrict a scope string's characters and length where it may reach a storage path or URL—Mimir/Loki/Cortex forbid `/`, spaces, `.`, `..` and cap length at 150 bytes (A1; Mimir's stated reason for `.` and `..` is "For security reasons", and that these rules protect storage paths is **Inferred**, A1); Hive notes filesystem path-length limits and reserved characters like `/` and `..` (C1); DuckDB documents percent-encoding for slashes (`url_encode` / `hive_partition_component`, B4); Iceberg REST's `%1F` separator triggered Servlet specification rejections (`apache/iceberg#14448`, A8); Go `log/slog` notes unescaped dots inside group/key names make group structure ambiguous (B9).
  - *Empty values:* Prometheus treats an empty label value as equivalent to an absent label (A8, Terms); Hive maps null/empty dynamic partition values to `__HIVE_DEFAULT_PARTITION__` (C1); VictoriaMetrics sets each missing or invalid tenant level to `0` independently, so a series with only an account label goes to `<account>:0` (A6); in an ordered path/map, both an empty collection (`[]` / `{}`) and an empty string inside a level (`""`) would arise.
  - *Coordination vs opaque values:* Mimir/Loki/Cortex accept opaque strings without a central registry (A1), whereas VictoriaMetrics creates a tenant on its first data point and expects tenant names, auth tokens, limits and accounting to be kept in a separate database managed by a service in front of the cluster (A6), Pulsar's tenants and namespaces are provisioned by operators (A3), and Keystone scopes a token to the target project (A7); whether Pulsar checks a topic's tenant on a write was not examined. Checking a host-supplied set locally at write time stays coordination-free (K8), but requires defining what happens under `NeverFailsNeverBlocks` (K2) when a value is not in the set.
- **What remains unknown:** whether downstream collectors escape arbitrary UTF-8 scope values before forming paths/columns or expect the client to restrict characters and lengths, and whether any host-supplied set (or per-level set) is checked at all and, if so, in the client or downstream (`docs/specs/transect-client.allium` L1491; `rough_ideas.md` L62).

### Open question 4: snapshot state table capture scope

Gist at `bf6deef` (`docs/specs/transect-client.allium` L1493): whether one capture of a tenant-scoped snapshot state table replaces one tenant's rows or every tenant's.

- **What the evidence bears on:** if a single tenant becomes an ordered multi-level scope key, replacement scope is no longer only binary (one tenant vs all tenants); it also raises whether a capture can replace a *prefix* subtree (for example all rows under `org=acme` across every `env`) or only one exact full scope key or the entire table. No comparable surveyed specifies snapshot-capture replacement semantics over a handle-bound multi-level scope key. Downstream, Delta Lake's batch writes offer replacement scoped by an explicit predicate (`replaceWhere`, checked by default against the incoming rows), by column equality or a Boolean condition (`replaceUsing`, `replaceOn`, since 4.3.0), or by every partition the incoming data touches (`partitionOverwriteMode`, legacy since 4.3.0, which warns that one misplaced row overwrites a whole partition) (C4). These are table-format writes behind `Excludes` (K4), not snapshot captures on a handle.
- **What remains unknown:** how a snapshot capture is expressed and bounded (open question 5), and whether prefix-scoped operations are desired at all.

### Open question 9: whether a namespace promises anything beyond a name

Gist at `bf6deef` (`docs/specs/transect-client.allium` L1497): whether a namespace promises anything beyond a name ("Until decided, it is a name only.").

- **What the evidence bears on:** across comparables, "namespace" spans pure object grouping (Iceberg catalog `Namespace`, A8), a container whose metrics are isolated so different applications' metrics are not mistakenly aggregated (CloudWatch, Terms), policy/quota/isolation boundaries (Kubernetes `Namespace`, A2; Pulsar `tenant/namespace` holding retention/replication policies, A3), and a user-defined grouping level mapped into `constant_keyword` fields (`data_stream.namespace`, B5). In this repository, `rough_ideas.md` L34 notes atomic publish per namespace as a downstream concern (`Excludes` L40).
- **What remains unknown:** whether table namespaces and per-row scope levels remain completely separate concepts (table-level metadata vs row-level attribution), or whether any policy or publishing guarantee attaches to either.

### Open question 10: one namespace per table, and a default namespace

Gist at `bf6deef` (`docs/specs/transect-client.allium` L1498): whether every table belongs to exactly one namespace, and whether there is a default namespace.

- **What the evidence bears on:** multi-level namespace models vary in both depth and defaults—Iceberg allows zero or more levels (A8; `Namespace.empty()` in `Namespace.java` at `apache-iceberg-1.12.0`; also research 21 L1562-L1563), Pulsar added a short default (`public/default` via PIP-11, A3) after requiring explicit `tenant/namespace`, CloudWatch has no default namespace ("There is no default namespace.", Terms), and Unity Catalog's names have three parts (`catalog.schema.table`) and BigQuery's three (`project.dataset.table`, `docs.cloud.google.com/bigquery/docs/tables-intro`); each has two containing levels above the table (A8; research 21 L1562 counts BigQuery's two, from BigQuery's `docs/tables`, read there and not quoted); Snowflake's levels were not examined ("Candidates not examined, or dropped"). On the first half of the gist, research 21 records tables placed in exactly one namespace with a named default when none is given (PostgreSQL, DuckDB, SQLite, ClickHouse, Paimon), in exactly one that must be named (BigQuery's dataset, unless a query request names a default), and in an optional or empty one (Avro, Protocol Buffers, Iceberg) (research 21 L1558-L1560). No comparable in this file was examined for an object placed in several namespaces at once, or in none. Terminologically, "namespace" is already defined in `docs/project/glossary.md` L33 as "A name that groups tables." (Terms).
- **What remains unknown:** whether table namespaces remain single-level strings independent of any multi-level row scope key, and whether a table may belong to no namespace or to several (open question 10).

### Open question 20: declaration validity, including column-name collisions with client-added fields

Gist at `bf6deef` (`docs/specs/transect-client.allium` L1504): what makes a declaration valid, including which names are allowed, keyed-table key rules, and what happens to a column name that collides with a field the client adds.

- **What the evidence bears on:** if ordered scope levels can optionally be materialized into fields or columns, the Group B and Group C comparables below illustrate distinct collision strategies (none was verified for B3; for B5, Elasticsearch disallows a document value that differs from a `constant_keyword` mapping value, which is a rule on values, not on names; see "Candidates not examined, or dropped"):
  - *Refuse at declaration, read or write time:* Apache Hive rejects any column name repeated between data columns and `PARTITIONED BY` at DDL analysis (`COLUMN_REPEATED_IN_PARTITIONING_COLS`, B1); BigQuery lists as a limitation of external Hive tables that partition keys and in-file columns cannot overlap (C5; how it is enforced is not stated); CPython `logging` raises `KeyError` at write time when `extra` collides with a `LogRecord` attribute (B9, which would violate `NeverFailsNeverBlocks` K2 if done on a write here).
  - *Keep out of data files by default:* Apache Hive (B1) and DuckDB (`WRITE_PARTITION_COLUMNS` default `false`, B4) omit partition columns from data files so path-derived columns do not duplicate in-file columns.
  - *Merge with explicit precedence:* Apache Spark merges overlapping data and partition schemas on read, keeping data-schema position and partition-schema type (`HadoopFsRelation`, `apache/spark#16030`, B2).
  - *Rename or qualify on clash:* Prometheus renames conflicting scraped labels to `exported_<name>` under `honor_labels: false` (B6); on queries spanning tenants, Grafana Loki adds `__tenant_id__` to results and prefixes a stream's own `__tenant_id__` with `original_` (A1; this is a system-added field meeting a data label, unlike `_extracted`, which suffixes colliding parser-extracted labels in B8); OpenTelemetry prefixes flattened instrumentation-scope labels with `otel_scope_` on Prometheus export (B7); Go `log/slog` qualifies subsystem attribute keys with `WithGroup` (B9).
  - *Separate envelope until downstream:* OpenTelemetry keeps `Resource`, `Instrumentation Scope` and signal attributes in separate containers in OTLP (B7), and `surface HandOver` today keeps `attribution` and `tenant` beside `row.values` (K4).
- **What remains unknown:** whether optional translation of scope levels into columns happens inside the client or only in the collector/store (behind `Excludes`, K4), whether level names are fixed at table declaration time (so `DeclareTable` could check collisions loudly under K4/K2) or chosen dynamically at write time (where a write cannot fail under K2), and what wire form `surface HandOver` takes (open question 15).
