# 30: Research an ordered key path in place of a single tenant

**Status:** ready-for-agent

**Blocked by:** None (can start immediately).

**External precondition:** Web research must be authorised in the session that picks this up.

**What to build:** The maintainer can see the prior art for a scope key of several ordered levels where this specification has one tenant, how such levels reach columns and storage paths downstream, and what the idea is called elsewhere, before deciding whether "tenant" stays. This ticket delivers findings. It recommends no design and chooses no name, does not edit the specification and adds no code.

The maintainer wrote the idea down on 2026-12-02, in `notes.md` at the repository root, as text that was never committed and is no longer there, so the note is kept here, quoted in full, as written: "For the whole tenant idea, maybe we should consider doing an array path-based key thing. Or at least for the user, it would maybe be an ordered key map? And then, optionally, it could they could end up being translated to additional fields or columns. And then, if a collector ends up dumping them out to a data lake or Iceberg or Duck Lake or something, the map could end up producing a Hive format in object storage or something? Maybe overall we drop the notion of tenant here and instead just refer to it as like a bounded context or something (as a more general concept)? I think it'd be good for us to do some research and look for prior art on this. And if not, if we can't find prior art on this specific idea or design, then the prior art could at least help to inform the terminology or naming."

The note asks for two things, in order: prior art for the design, and, failing that, prior art that informs the name. The research file reports both, and says plainly if no prior art for the design as a whole is found.

Where this sits. Tenant binding and tenant marking are inside the specification, under "Includes". What a collector does with a row afterwards is outside it: the "Excludes" block lists "The collector's internals, publishing, projection and object storage."

What the specification proposes and the repository says today. Check each before relying on it:

- **A tenant is one opaque identifier.** `ClientHandle.tenant` is an optional string, "an opaque identifier (open question 2)", and only an absent one is no tenant.
- **A table is tenant-scoped or tenant-free** (`TenantScope`), and a declaration that omits the scope is refused (`DeclareTable`), so every declared table states one (`DeclaredTablesStateTheirTenantScope`).
- **A row is marked** attributed, unattributed or untenanted (`Attribution`).
- **A handle scopes a tenant binding**, and a write may name its own tenant: the rules bind `tenant ?? handle.tenant`.
- **A slot** of a keyed state table is one key within one tenant marking (Vocabulary).
- **The hand-over** carries each row's attribution and tenant beside its values (`surface HandOver`).
- **The glossary.** `docs/project/glossary.md` has entries for Tenant, Unattributed, Dropped tenant and Namespace.
- **The brief.** `rough_ideas.md` records "Shared files with a tenant column" for tenant isolation, with an optional projection service writing tenant-specific files, and per-tenant segmentation as a goal.

What to investigate:

- **Prior art for the shape.** Systems where a write or a unit of work carries a scope of several ordered levels: an array path, an ordered map of keys to values, a hierarchy of organisation, project and environment, or a list of namespace levels. For each: what a level means, who names the levels, whether their number and order are fixed, and why.
- **Levels and columns.** How comparables turn levels into fields or columns, whether that is optional, and what they do when a level's name meets a column's.
- **Levels and storage paths.** How levels map to Hive-style partition paths, and to partitioning in Iceberg and DuckLake, and what the authors of each say it costs: a level's cardinality, many small files, a level renamed or reordered later, and a partition scheme that changes.
- **Terms.** What prior art calls such a key and its levels. For each term, "bounded context" among them: where it comes from, what it already means there, and whether that meaning matches this use. The note offers "bounded context" as a more general concept; report what the term means in its source, and choose nothing.
- **What would change here.** Which parts of the specification rest on a tenant being one identifier: `TenantScope`, `Attribution`, a handle's binding and a write's override, a slot, a dropped tenant with its counter and its log record (`tenant_dropped`), the hand-over, and the per-tenant segmentation in the brief, where a row reaching the wrong consumer is costly. Report what each would face. Propose no wording.
- **A producer's identity as levels.** Whether any comparable carries the identity of the application or component that produced a row as levels of the same key. Ticket 31 researches how a producer identifies itself, and asks the same of the comparables it surveys; report here only whether the two are one key or two in each comparable this ticket surveys, and why. If ticket 31's research file exists by then, read it and say where the two files differ on a system both cover. Do not edit it.

Where to start: `research/02-a-tenant-named-for-a-tenant-free-table.md`, which surveyed tenants, namespaces and partition keys named on a write (Kubernetes namespaces, Mimir and Loki tenants, Spark's partition clause, Cosmos DB's partition key, Weaviate's tenants and several multi-tenancy frameworks) for a different question; it read Hive's rule for a partition spec on a non-partitioned table only in part, and did not survey Hive-style paths. `research/21-what-makes-a-declaration-valid.md`, "Namespaces (open question 10)", whose "Levels" entry records how many namespace levels each comparable has. The glossary entries above.

Related open questions, by number and gist, at the time of writing. Check each against `docs/specs/transect-client.allium` before relying on it. Say what the evidence bears on each. Do not resolve them:

- 2: whether the client accepts any non-empty tenant identifier or checks a host-supplied set, and whether an empty one counts as no tenant.
- 4: whether one capture of a tenant-scoped snapshot state table replaces one tenant's rows or every tenant's.
- 9: whether a namespace promises anything beyond a name.
- 10: whether every table belongs to exactly one namespace, and whether there is a default namespace.
- 20: what makes a declaration valid, including a column name that collides with a field the client adds.

**Research file:** `research/30-an-ordered-key-path-in-place-of-a-single-tenant.md`, created by the agent that works this ticket. `CONTEXT.md`'s table of research files lists it. Follow "Citing a comparable" in `CONTEXT.md`: a comparable justifies only with a reason its authors stated and an argument that the reason fits this client; otherwise it informs. A fit that rests on an Inferred step only informs.

**Adversarial review:** Follow `.scratch/client-spec/REVIEW.md` with the lenses for research, sources and reasoning, at two key moments: after the findings are drafted and before any fit verdict is written; and before hand-back. Questions to put to the reviewers:

1. Does each source say what the research file claims, and is every quotation verbatim? Is each "why" stated by the system's own authors?
2. Is each term's meaning taken from the source that coined or defines it, and is a term said to match this use where its source means something else?
3. Does each fit argument face the differences: a key bound on a handle and overridable on a write, a write that never fails and never blocks, and a collector and store the specification excludes?
4. Does the file recommend or imply a design, a name, or an answer to open question 2, 4, 9, 10 or 20?

- [ ] Prior art for the shape, levels and columns, levels and storage paths, terms, what would change here and a producer's identity as levels are each covered, each comparable with every field under "Citing a comparable" in `CONTEXT.md`
- [ ] At least one comparable that chose otherwise, a single flat tenant among them, is recorded with its why
- [ ] The file says whether prior art for the design as a whole was found, and where was looked if not
- [ ] Each claim only a measurement could settle is listed as a follow-up, with what would be measured and on what data; none is measured here
- [ ] The file says what the findings bear on for open questions 2, 4, 9, 10 and 20, resolves none, and recommends no design and no name
- [ ] A "Hand-back" section appended to this ticket summarises the findings and points to the research file
- [ ] The adversarial review ran at each key moment as `REVIEW.md` says, and the hand-back lists every finding with its verdict, its resolution and the reviewing model
- [ ] No tracked file other than this ticket and its research file is changed, and no code is added
