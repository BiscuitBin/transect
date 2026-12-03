# 31: Research how an application and its components identify themselves

**Status:** ready-for-agent

**Blocked by:** None (can start immediately).

**External precondition:** Web research must be authorised in the session that picks this up.

**What to build:** The maintainer can see what comparable systems make a producer state about itself, how they keep producers and their tables distinct when several feed one collector and one store, and why, before deciding what this client's hand-over says about where a row came from. This ticket delivers findings. It recommends no identity scheme, does not edit the specification and adds no code.

The maintainer wrote the idea down on 2026-12-02, in `notes.md` at the repository root, as text that was never committed and is no longer there, so the note is kept here, quoted in full, as written: "For the various tables and such, we should make sure that each application and each component of an application is able to uniquely identify itself in the broader system, considering that we could end up having multiple services contributing data into a single collector and ultimately a single storage system for data lake."

Where this sits. What a hand-over carries is inside the specification, under "Includes". Several applications meeting in one collector or one store is outside it: the "Excludes" block lists "The collector's internals, publishing, projection and object storage." `research/21-what-makes-a-declaration-valid.md` says the same of tables declared by different applications meeting downstream.

What the specification proposes and the repository says today. Check each before relying on it:

- **A run has an id.** One establish is one run, and its id is a UUIDv7 (`Run`, `uuid_v7`).
- **What a hand-over says about its source.** It carries the run id and `last_position` once per run, each table's definition, and each row's table, position, observed time, attribution, tenant and values (`surface HandOver`). It carries nothing else about the producer: no application, service, instance, version or component.
- **A table is known by its namespace and name**, until open question 10 is decided, and a namespace is a name only, until open question 9 is decided.
- **Nothing is checked across processes.** A declaration that conflicts with an earlier one is refused within its own confluence (`DeclareTable`). `CONTEXT.md`, under "Changed definitions", records that the maintainer chose for the MVP to check nothing across processes and keep conflicting versions side by side downstream. Whether a declaration carries a version or a definition hash is open question 13.
- **Low coordination is standing guidance**, which bears on how an identity could be made unique: "as much as possible we should strive for coordination free solutions or at least low coordination" (`CONTEXT.md`).

What to investigate:

- **What a producer states.** What comparable systems make or let a producer say about itself: a service or application, an instance, a version, a component or library within the application, a deployment environment. Which are mandatory, which have defaults, and the stated why for each.
- **Uniqueness and coordination.** Whether each makes an identity unique across a fleet, how, and with how much coordination: generated ids, names taken from the platform, ids a broker or a registry hands out, a combination; what they do when two producers claim the same identity; and what they say about ids that change at every restart.
- **A component inside an application.** How comparables tell apart the parts of one application that each emit data, such as a library or a module, and whether that identity belongs to the declaration, to each row or to the producer.
- **Names that stay distinct downstream.** How table, metric or stream names from several applications are kept from colliding in one collector and one store: a prefix, a namespace, a producer attribute beside the name, or nothing; and what each system does when two producers define one name differently.
- **Where identity is stated.** In a declaration, in configuration, when the library is started, or on what is sent; who supplies it, the application or its platform; and why.
- **Tying a run to a producer.** How a run id or an equivalent session id is tied to a producer downstream, and what a consumer can and cannot tell from the id alone.
- **Identity and a tenant-like key.** Whether any comparable carries a producer's identity and a tenant, or another scope key, as one thing or keeps them apart, and why. Ticket 30 researches the key itself, and asks the same of the comparables it surveys; report here only how each comparable this ticket surveys relates the two. If ticket 30's research file exists by then, read it and say where the two files differ on a system both cover. Do not edit it.

Where to start: `research/15-table-definitions-over-time.md`, C4, on OpenTelemetry identifying a metric by its Resource, its instrumentation Scope and its name. `research/12-hand-over-confirmation-and-purge.md`: C1 on Kafka's producer id, C2 on UUIDv7, and C7, which quotes a comment on an OTLP pull request about a mandatory `service.instance.id`. `research/21-what-makes-a-declaration-valid.md`, "Open question 10: one namespace per table, and a default namespace", on namespaces as a way for separate parties to share one set of names. `surface HandOver` in the specification.

Related open questions, by number and gist, at the time of writing. Check each against `docs/specs/transect-client.allium` before relying on it. Say what the evidence bears on each. Do not resolve them:

- 9: whether a namespace promises anything beyond a name.
- 10: whether every table belongs to exactly one namespace, and whether there is a default namespace.
- 13: whether a declaration carries a version or a definition hash.
- 15: the form a hand-over is carried in.
- 20: what makes a declaration valid, including which table and namespace names are allowed, and a column name that collides with a field the client adds.
- 25: whether a hand-over also carries the stored position.

**Research file:** `research/31-how-an-application-and-its-components-identify-themselves.md`, created by the agent that works this ticket. `CONTEXT.md`'s table of research files lists it. Follow "Citing a comparable" in `CONTEXT.md`: a comparable justifies only with a reason its authors stated and an argument that the reason fits this client; otherwise it informs. A fit that rests on an Inferred step only informs.

**Adversarial review:** Follow `.scratch/client-spec/REVIEW.md` with the lenses for research, sources and reasoning, at two key moments: after the findings are drafted and before any fit verdict is written; and before hand-back. Questions to put to the reviewers:

1. Does each source say what the research file claims, and is every quotation verbatim? Is each "why" stated by the system's own authors?
2. Is an attribute said to be mandatory, or unique, where its source only recommends it or leaves uniqueness to the operator?
3. Does each fit argument face the differences: coordination-free or low-coordination guidance, a declaration and an establish that may fail loudly and a write that never fails and never blocks, a run id that is new at every establish, a hand-over pushed to a collector the specification excludes, and ephemeral pods as a leaning?
4. Does the file recommend or imply an identity scheme, a field for the hand-over, or an answer to open question 9, 10, 13, 15, 20 or 25?

- [ ] What a producer states, uniqueness and coordination, a component inside an application, names that stay distinct downstream, where identity is stated, tying a run to a producer, and identity beside a tenant-like key are each covered, each comparable with every field under "Citing a comparable" in `CONTEXT.md`
- [ ] At least one comparable that chose otherwise, one in which a producer does not identify itself among them, is recorded with its why
- [ ] Each claim only a measurement could settle is listed as a follow-up, with what would be measured and on what data; none is measured here
- [ ] The file says what the findings bear on for open questions 9, 10, 13, 15, 20 and 25, resolves none, and recommends no identity scheme
- [ ] A "Hand-back" section appended to this ticket summarises the findings and points to the research file
- [ ] The adversarial review ran at each key moment as `REVIEW.md` says, and the hand-back lists every finding with its verdict, its resolution and the reviewing model
- [ ] No tracked file other than this ticket and its research file is changed, and no code is added
