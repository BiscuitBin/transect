# 31: Research how an application and its components identify themselves

**Status:** handed back on 2026-12-04: findings in the research file and the maintainer's answers recorded, recommending no identity scheme and resolving no open question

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

- [x] What a producer states, uniqueness and coordination, a component inside an application, names that stay distinct downstream, where identity is stated, tying a run to a producer, and identity beside a tenant-like key are each covered, each comparable with every field under "Citing a comparable" in `CONTEXT.md`
- [x] At least one comparable that chose otherwise, one in which a producer does not identify itself among them, is recorded with its why
- [x] Each claim only a measurement could settle is listed as a follow-up, with what would be measured and on what data; none is measured here
- [x] The file says what the findings bear on for open questions 9, 10, 13, 15, 20 and 25, resolves none, and recommends no identity scheme
- [x] A "Hand-back" section appended to this ticket summarises the findings and points to the research file
- [x] The adversarial review ran at each key moment as `REVIEW.md` says, and the hand-back lists every finding with its verdict, its resolution and the reviewing model
- [x] No tracked file other than this ticket and its research file is changed, and no code is added

## Hand-back

The work is in `research/31-how-an-application-and-its-components-identify-themselves.md`, beside the issues folder. This section summarises it. The file reports findings: it recommends no identity scheme and no field for the hand-over, the specification is not edited, open questions 9, 10, 13, 15, 20 and 25 are still open, and no code is added.

### The maintainer's answers

Asked on 2026-12-03 (the maintainer's local time), before any fetch:

> Ticket 31's External precondition: is web research authorised for this ticket? Scope: read-only fetching by me, my survey and triage subagents, and the Codex and agy reviewers. Nothing posted, filed or sent. Separately, the baseline `just check` on this fresh worktree may need `just sync` and `just install-allium`, which reach the network. May I run them?

Answer: "Web + sync/install".

Asked the same day, after the first baseline failed:

> The baseline `just check` on this fresh worktree failed at `fuzz-build`: "error: no such command: `fuzz`", last line "error: recipe `check` failed on line 473 with exit code 101". `cargo-fuzz` is installed only by `just install-tools`, which reaches the network and wasn't in the earlier authorisation (only sync and install-allium). May I run `just install-tools` and re-run the baseline?

Answer: "Run install-tools".

### Findings

Thirteen comparables in three groups, and the run id's own format: telemetry (A1 OpenTelemetry, A2 Prometheus, A3 Datadog, A4 statsd), logs and events (B1 syslog, B2 Elastic Common Schema and Beats, B3 CloudEvents, B4 Sentry), data pipelines (C1 Kafka, C2 Snowplow, C3 Segment and RudderStack, C4 OpenLineage, C5 Grafana Mimir and Loki) and D1 UUIDv7 (RFC 9562). Each has every field under "Citing a comparable"; where a field could not be filled, the section says what was not examined. The file's "Across the seven areas" gives the detail; in short:

- **What a producer states.** A producer's name is required by some (OpenTelemetry's `service.name`, CloudEvents' `source`, Kafka Streams' `application.id`, the Pushgateway's `job`, Snowplow's Java tracker), filled in by default by others (Loki, Datadog, Beats, Sentry's environment), and both in OpenTelemetry. Instance, version and environment are optional nearly everywhere. The software that sends often names itself apart from the application.
- **Uniqueness and coordination.** Mostly an obligation on whoever sets the value, with nothing that detects a breach; generated ids (random UUIDs) need no coordination. Kafka's broker hands out producer ids and fences a duplicate `transactional.id`; Prometheus refuses a configuration that repeats a `job_name`; Sentry merges a reused release name. Ids new at every restart are kept beside persisted ones (Beats) or accepted at a stated cost (OpenTelemetry).
- **A component inside an application.** Stated once per handle (OpenTelemetry's instrumentation scope, Snowplow's tracker namespace), on each event (ECS's module and dataset), in the name (Prometheus, statsd), or as an identity of its own (Sentry's project per component, OpenLineage's job per task).
- **Names that stay distinct downstream.** A producer attribute beside the name (OpenTelemetry, Prometheus), a prefix or namespace in the name (syslog, CloudEvents, Snowplow, OpenLineage), names derived from a shared convention (OpenLineage datasets), or nothing (statsd).
- **Where identity is stated.** At start-up in configuration, by the platform (Prometheus's server, Datadog's Agent, OpenTelemetry's detectors), on every message, or by a credential (RudderStack, Sentry's DSN).
- **Tying a run to a producer.** Carried together (OpenLineage, Beats, Sentry sessions), or kept inside a session (Kafka). By the comparables' own design, an id alone tells a consumer nothing about its producer.
- **Identity and a tenant-like key.** Kept apart (Mimir and Loki's header, Kafka's principal, Elastic's namespace fields), two readings (Sentry), resolved together from one credential (RudderStack), or no tenant concept.
- **Chose otherwise.** statsd, Prometheus scraping and a plain Kafka producer do not identify the producer; Kafka coordinates where most avoid it; UUIDv1 with a hardware MAC address carries the host.
- **Fit.** The thirteen comparables inform. D1 justifies one narrow statement about the run id's format (see the questions below). The constraints K1 to K10 are set out under "Fit", and each comparable faces K1 to K5.
- **What the findings bear on.** `surface HandOver` and open questions 9, 10, 13, 15, 20 and 25, each reported with its limits. None is resolved.
- **Follow-ups only a measurement could settle.** Five, each with what would be measured and on what data; none was measured.

**Ticket 30.** Its research file, `research/30-an-ordered-key-path-in-place-of-a-single-tenant.md`, did not exist in ticket 30's worktree when checked at the start of the work, during the second review, and at 2026-12-04 09:48 UTC before hand-back, in ticket 30's worktree and in every branch of this repository, so there was nothing to compare. Ticket 30's file was not edited.

### Adversarial review

- **Key moments and rounds.** Two rounds at each key moment, as `REVIEW.md` allows. The first key moment reviewed the findings before any fit was written; the second, the whole file with "Fit" and "What the findings bear on". Each reviewed draft is identified by its sha256 under `ai_tmp/client-spec-review/31/<moment>-round-<n>/reviewed-draft.sha256`; nothing was committed between rounds.
- **Tools, models and why.**
  - Key moment 1, round 1: sources on Codex (codex-cli 0.172.0) with `gpt-6-astra`, because it opens links without limit and the file cites over a hundred; reasoning on Antigravity's `agy` 1.5.23 with `gemini-4-neon-high`, which opens few links and was asked to reason.
  - Key moment 1, round 2: sources on Codex `gpt-6-astra`; reasoning on Codex `gpt-6.2-sol`, because `agy` refused with "RESOURCE_EXHAUSTED (code 429): Individual quota reached. Please upgrade your subscription to increase your limits. Resets in 3h57m52s." A probe of `gemini-4-carbon-high` returned the same quota error. `REVIEW.md` says to run the lens on the other tool; Sol was chosen as a second model.
  - Key moment 2, round 1: sources on Codex `gpt-6.2-sol`, reasoning on Codex `gpt-6-astra`, each a lens that model had not held. `agy` was probed again at 08:51 UTC and was still over quota ("Resets in 3h24m35s").
  - Key moment 2, round 2: sources on `gpt-6-astra`, reasoning on `gpt-6.2-sol`.
  - Both tools were used across the ticket; `agy` only in the first round, for the reason above.
- **Evidence of the model.** Each Codex session header names its model: sessions `01a24006-14e2-7eb2-86b1-dc39d0feb2af`, `01a24021-9d5d-78a0-8eea-65128c481d14`, `01a24022-529a-7432-bbc4-a2ea76acab4c`, `01a24040-9ffc-7a01-9aa5-d5457e98af73`, `01a24040-a019-7f41-aec1-92cd2fda4b92`, `01a2405b-0419-7eb0-998c-e46099dae2aa` and `01a2405b-0419-7260-865b-98de0f0c7fd2`. `agy`'s JSON names no model; the evidence is the `--model` flag and conversation `b92036ab-6dcb-4d90-b227-acaa61277677`.
- **Preflight.** Each tool fetched two URLs and quoted their first lines before any review: Codex with `gpt-6-astra` (session `01a23fe8-5ce5-7932-8405-5e8c13210d05`), `agy` with `gemini-4-neon-high` (conversation `bac531b8-38fd-4417-b518-b4ef26005c1f`), whose probe of a write was refused by the deny rule.
- **Fences.** `agy` ran in its default mode, fenced, from a scratch copy of the files outside the worktree, with a session-only `--settings` allow rule for `command(curl *)`, deny rules for `write_file(*)`, `edit_file(*)`, `replace_file_content(*)` and `write_to_file(*)`, the prompt attached to `-p=`, and never with its permission prompts skipped. Codex ran with `--search` in a read-only sandbox from a scratch copy. After every run, the scratch copies' hashes were checked and were unchanged. The worktree's only changes, throughout, were this ticket and the research file: `git diff --stat main` and `git status --short` showed nothing else at the end.
- **Inputs.** Each reviewer had the ticket, `CONTEXT.md`, `REVIEW.md`, the research file and the specification; from the second round on, also the diff of what had changed since the round before, and was told which passages no reviewer had seen. No reviewer was given the author's conclusions.
- **Triage.** Fresh Claude Code subagents on Claude Opus 5.5 (`claude-opus-5-5`), none of them the author or a reviewer: one per lens in every round but the last, and one for both lenses in the last, because its findings overlapped. They read the web read-only and wrote exact replacement texts; where two touched one passage they agreed who would edit it. The author, also on Claude Opus 5.5, applied the edits with a script that refuses an edit whose old text is not unique, and re-ran the quotation check after each round. The author read the first round's two triages in full; for the later rounds, each verdict and the edits to "Fit" and "What the findings bear on", with a scan of the rest for recommending words; and after the last round, every edit and then "Fit" to the end of the file.

**Every finding.** 75 numbered findings over four rounds, and the reviewers' suspicions. One was invalid (key moment 1, round 1, sources 1: B1.35 is in RFC 5424, split by a page break). None was out of scope. The rest were valid, in whole or in part; one (key moment 1, round 2, reasoning 7) needed no edit because another fix already covered it. "Moment.round" reads 1.1 for the first key moment's first round, and so on; S marks the reviewers' suspicions.

| Moment.round, lens (tool, model) | # | Finding | Verdict | Resolution |
| --- | --- | --- | --- | --- |
| 1.1, sources (Codex Astra) | 1 | B1.35 is not in RFC 5424 | Invalid | It is §7.2.2, split by a page break; the check strips page headers and footers |
| 1.1, sources (Codex Astra) | 2 | A producer id is presented as lasting one session | Valid | At 4.4.0 a running producer gets a new PID when its epoch is exhausted; C1.42, C1.43 added, table and summary narrowed |
| 1.1, sources (Codex Astra) | 3 | "One schema per topic" overstates Confluent's default strategy | Partly valid | Quotation faithful; paraphrase replaced, C1.44 to C1.46 added |
| 1.1, sources (Codex Astra) | 4 | Segment and RudderStack summaries state unverified behaviour | Partly valid | Segment marked Unverified everywhere; RudderStack's source-id route scoped to its `/internal` endpoints (C3.16 to C3.22) |
| 1.1, sources (Codex Astra) | 5 | statsd summary generalises counter summation | Valid | Scoped to counters, gauges added (A4.19, A4.20), Inferred kept |
| 1.1, sources (Codex Astra) | 6 | "One name is commonly required" runs defaults and requirements together | Valid | Bullet split into required and filled in |
| 1.1, sources (Codex Astra) | 7 | UUIDv1 need not carry the host's MAC address | Valid | Qualified, D1.11, D1.12 added |
| 1.1, sources (Codex Astra) | 8 | Not every syslog header field may be the NILVALUE | Valid | Named the four identity fields |
| 1.1, sources (Codex Astra) | S1, S2 | Segment's server; further rationales behind "No stated rationale found" | Agreed, no change | Segment stays Unverified; the file says where each search looked |
| 1.1, reasoning (agy Neon) | 1 | Required and defaulted run together | Valid | Rebased on sources 6; Pushgateway `job` and Datadog's conditional "required" (A3.10) added |
| 1.1, reasoning (agy Neon) | 2 | `deployment.environment.name` "out of identity altogether" | Valid | It identifies its entity; reworded |
| 1.1, reasoning (agy Neon) | 3 | "Nothing checks it" has counter-examples | Partly valid | Prometheus's load-time check added (A2.30); generalisation narrowed; Pulsar and MQTT recorded under candidates not examined |
| 1.1, reasoning (agy Neon) | 4 | Sentry, Kafka, Elastic misfiled under "Kept apart" | Valid (Sentry, Kafka); partly valid (Elastic) | Two readings for Sentry; Kafka's mapping marked Inferred; Elastic's counter-evidence carried into the summary |
| 1.1, reasoning (agy Neon) | 5 | Constraints behind choices missing | Partly valid | Added where a fetched source held them (C2.20, C2.21, C5.23 to C5.25, D1.13); "not examined" said elsewhere |
| 1.1, reasoning (agy Neon) | 6 | KIP-98's reasons misattributed | Valid | Split by the two questions the design document answers |
| 1.1, reasoning (agy Neon) | 7 | Segment and RudderStack misfiled as not identifying | Valid | Credential-based identity said, as Inferred |
| 1.1, reasoning (agy Neon) | 8 | Five unlabelled or non-sequitur inferences in A1 and B2 | Valid (4), partly valid (1) | Precedence order corrected; PR #3222's objections added (A1.75, A1.76); tenant inference and B2 non-sequitur reworded; A1.77 added |
| 1.1, reasoning (agy Neon) | 9 | Scope "stated once" and "on every point" | Valid | Once per handle and per batch; labels only on Prometheus export |
| 1.1, reasoning (agy Neon) | 10 | statsd issue #134 is not about producer identity | Valid | Scoped; application to producer identity marked Inferred |
| 1.1, reasoning (agy Neon) | 11 | Four precision slips in tables and C2 | Valid (2 partly) | Loki's tenant header, Kafka's `client.id` default, OpenLineage's `job`, Snowplow's per-schema tables corrected |
| 1.1, reasoning (agy Neon) | S1 to S3 | Datadog page, relabelling, PR #3222 history | Settled | Datadog cached and quoted (A3.10); relabelling already Unverified; PR history fetched |
| 1.2, sources (Codex Astra) | 1 | Snowplow assumed one schema repository | Valid | Resolver's ordered registries quoted (C2.22 to C2.26) |
| 1.2, sources (Codex Astra) | 2 | OpenLineage's UUIDv7 reason missed | Valid | Contributor's reason, caveat and a reviewer's objection added (C4.36 to C4.43) |
| 1.2, sources (Codex Astra) | 3 | A duplicate static member does not always fence the older | Valid | Protocol-dependent outcome quoted (C1.47 to C1.51) |
| 1.2, sources (Codex Astra) | 4 | Producer-id claims omit the idempotence condition | Valid | Qualified in four places (C1.52, C1.53) |
| 1.2, sources (Codex Astra) | 5 | Datadog's APM requirement generalised | Valid | Placed in its Kubernetes context; Agent defaults added (A3.11 to A3.14) |
| 1.2, sources (Codex Astra) | S1, S2 | Kafka 4.4.0 as latest; commit pins as newest | Refuted; nothing claimed | No change |
| 1.2, reasoning (Codex Sol) | 1 | Sentry enforces release uniqueness on the server | Partly valid | The server keeps one release per name and merges a duplicate silently (B4.41, B4.42); "detects a breach" still holds |
| 1.2, reasoning (Codex Sol) | 2 | Confluent's check read as a check on every record | Valid | Registration-time check, `NONE` compatibility and off-by-default broker validation added (C1.54 to C1.56) |
| 1.2, reasoning (Codex Sol) | 3 | Snowplow single registry; columns by major version | Valid | Registry part fixed by sources 1; BigQuery Loader 1.x full version added (C2.27) |
| 1.2, reasoning (Codex Sol) | 4 | SDK baseline and entity rule treated as one | Valid | Entity rule scoped (A1.78, A1.79); A1.56 labelled one reviewer's comment |
| 1.2, reasoning (Codex Sol) | 5 | Scope labels a default; overlap rule left out | Valid, narrowed | A1.80, A1.81 added; type rule pointed to research 15 |
| 1.2, reasoning (Codex Sol) | 6 | Idempotence condition; retries against re-sends | Valid | Condition fixed by sources 4; re-sends scoped (C1.57, C1.58) |
| 1.2, reasoning (Codex Sol) | 7 | Static membership fencing | Valid | Already fixed by sources 3; no edit |
| 1.2, reasoning (Codex Sol) | 8 | RudderStack's source-id check and a run id | Partly valid | Check is existence and enablement; job-run id on every route (C3.23 to C3.27) |
| 1.2, reasoning (Codex Sol) | 9 | Datadog generalised | Valid | Mostly fixed by sources 5; Fargate logs case and A3.7's condition added (A3.15) |
| 1.2, reasoning (Codex Sol) | 10 | Prometheus configurable behaviour shown as fixed | Partly valid | Relabelling and the Pushgateway's switchable check added (A2.31, A2.32) |
| 1.2, reasoning (Codex Sol) | 11 | OpenLineage convergence needs one convention; START and terminal events | Valid | Added (C4.44, C4.45) |
| 1.2, reasoning (Codex Sol) | 12 | statsd gauges and "the reason found" | Valid | Signed gauges add (A4.21); reason marked Inferred |
| 1.2, reasoning (Codex Sol) | 13 | CloudEvents intermediary rule | Valid | "may need to be considered" restored |
| 1.2, reasoning (Codex Sol) | 14 | Follow-up 1 counts only a lower bound | Valid | Follow-up reworded |
| 1.2, reasoning (Codex Sol) | S1, S2 | A1.75, A1.76; dedup key space | Verbatim; stays Unverified | No change |
| 2.1, sources (Codex Sol) | 1 | OpenTelemetry Python now sets the instance id by default | Valid | Python SDK 1.43.0 change quoted; A1.51 dated as a snapshot (A1.82 to A1.84) |
| 2.1, sources (Codex Sol) | 2 | Fit turns the overlap rule into identity detection | Valid | Single-writer rule scoped to all metric streams; overlap is not detection |
| 2.1, sources (Codex Sol) | 3 | Prometheus K2 omits what a Pushgateway caller sends | Valid | Caller states `job`; a reused key replaces silently; the 400 is a default; lifecycle reason added |
| 2.1, sources (Codex Sol) | 4 | CloudEvents' reason and K2 have narrower scope | Valid | B3.20 to B3.22 scoped to `id`; "no registry" marked Inferred; Go SDK refuses a missing `source` at send (B3.31 to B3.33) |
| 2.1, sources (Codex Sol) | 5 | Kafka fencing can surface before a write; persistence reason | Partly valid | Persistence half already fixed (reasoning 2); construction failure traced and fencing on all transaction calls (C1.59 to C1.61) |
| 2.1, sources (Codex Sol) | 6 | Datadog's defaults are conditional | Valid | Conditions restored in Fit |
| 2.1, sources (Codex Sol) | 7 | Snowplow requires two names, each with its purpose | Valid | Both names and purposes given |
| 2.1, sources (Codex Sol) | 8 | RudderStack also takes the job-run id from the payload | Valid | Added (C3.28, C3.29) |
| 2.1, sources (Codex Sol) | 9 | D1's verdict exceeds the RFC and the specification | Partly valid | D1.8 is said of the timestamp; the claim rests on the layout (D1.1); merged with reasoning 1 |
| 2.1, sources (Codex Sol) | 10 | K6 erases a cross-process check at establish | Valid | K6 narrowed to declarations; the one check across processes, on a storage location at establish (`OneWriterProcessPerInstance`), quoted |
| 2.1, sources (Codex Sol) | 11 | Open question 20's renaming rules generalised | Valid | Each rule scoped to its own case |
| 2.1, sources (Codex Sol) | 12 | Pulsar is a broker-enforced counter-example left outside | Partly valid | Confirmed from the 4.1.x page; kept under candidates not examined; question for the maintainer |
| 2.1, sources (Codex Sol) | 13 | OpenLineage fit cites obsolete naming wording | Valid | Current wording (C4.9) cited |
| 2.1, sources (Codex Sol) | 14 | Open question 13 summary generalises two conditional choices | Valid | Snowplow's full-version case and Kafka's condition restored |
| 2.1, sources (Codex Sol) | 15 | OpenTelemetry's restart wording was removed, not untraced | Valid | PR #312's commit cited |
| 2.1, sources (Codex Sol) | S1 to S3 | A1.56, A1.44 and PR #3222; material outside the copies; where OpenLineage refuses an event without `producer` | Confirmed (two); out of scope (one) | No change; the third is already "not examined" |
| 2.1, reasoning (Codex Astra) | 1 | D1's "justifies" rests on an implementation choice | Valid | Narrowed to the format: a UUIDv7 needs no coordination to be made; verdict kept, question for the maintainer |
| 2.1, reasoning (Codex Astra) | 2 | Three identity lifetimes run together | Valid | A1 and C1 lines separate instance id, run id and `transactional.id`; Kafka's need moved to "does not hold" |
| 2.1, reasoning (Codex Astra) | 3 | OpenLineage's run-plus-job pairing under "holds" | Valid | Moved to "does not hold" (K8) |
| 2.1, reasoning (Codex Astra) | 4 | K1 to K5 not examined for every comparable | Valid | A list after the entries covers each pairing; a receiver's error said to show nothing about K2 |
| 2.1, reasoning (Codex Astra) | 5 | Open question 13 "does not bear on" contradicts its evidence | Valid | Evidence and limits reported (K4, K6) |
| 2.1, reasoning (Codex Astra) | 6 | Open question 20 omits prevention evidence | Partly valid | ECS naming (B2.34, B2.35) and Snowplow's sandboxing reason (C2.18) added |
| 2.2, sources (Codex Astra) | 1 | UUIDv7 summaries overstate what a consumer can infer about order | Valid | "in conjunction with an embedded counter" restored, the counter optional, limits on order given, in four places |
| 2.2, sources (Codex Astra) | 2 | Beats' persisted id can fail at start-up | Valid | Failure path added (B2.51, B2.52) and said in Fit B2's K2 |
| 2.2, sources (Codex Astra) | 3 | Sentry's session lifetimes were examined | Valid | B4's K3 uses B4.35's two session lifetimes |
| 2.2, reasoning (Codex Sol) | 1 | D1's "justifies" still exceeds the RFC | Partly valid | Verdict kept, narrowed to the RFC's own words: a run id, as a UUID, can be made without requiring coordination (D1.4, D1.9); implementation claims moved out; question for the maintainer |
| 2.2, reasoning (Codex Sol) | 2 | A UUIDv7's timestamp does not establish creation order | Valid | Same edits as sources 1 |
| 2.2, reasoning (Codex Sol) | 3 | Open question 13 misses Snowplow's recovered table and schema hash | Valid | Added (C2.28 to C2.30) in C2 and under open question 13 |
| 2.2, reasoning (Codex Sol) | 4 | Open question 13 repeats the blanket cross-process claim | Valid | Says "no declaration", as K6 does |
| 2.2, reasoning (Codex Sol) | 5 | OpenTelemetry's collector reason and restart cost | Valid | Collector line turns on what a collector can tell (A1.7); crash-loop cost tied to restarts |
| 2.2, reasoning (Codex Sol) | 6 | CloudEvents and Kafka failures misplaced against K2 | Partly valid | CloudEvents' send is both write and hand-off; Kafka's fencing on a transactional send quoted (C1.62 to C1.64) |
| 2.2, reasoning (Codex Sol) | 7 | Open question 15 drops evidence for carrying no identity | Valid | statsd, scraped Prometheus and the Pushgateway's advice added with their limits |
| 2.2, reasoning (Codex Sol) | 8 | C5 treats a tenant–producer relation as settled | Valid | States the current row shape and leaves the relation open |
| 2.2, reasoning (Codex Sol) | 9 | Open questions 9 and 10 flatten namespace evidence | Partly valid | Wording fixed; Marquez's historical `default` (C4.46) and one namespace per object added, with a pointer to research 21 |
| 2.2, reasoning (Codex Sol) | 10 | Open question 20 omits rules on valid names | Partly valid | Research 21's; pointer and the incidental limits this file holds |
| 2.2, reasoning (Codex Sol) | 11 | Open question 25 assumes runs are told apart | Valid | Assumption stated, with run-id collisions |
| 2.2, reasoning (Codex Sol) | 12 | RudderStack warning read across two paths | Valid | Scoped to the internal batch path |
| 2.2, reasoning (Codex Sol) | 13 | Datadog's `version` inputs omitted | Valid | Image tag or Git SHA, and nothing when neither (A3.16) |
| 2.2, both | S | Ticket 30 recheck; research 12's D1 verdict | Not findings | Ticket 30 checked again at hand-back; research 12 cross-reference narrowed |

### Questions for the maintainer, and the answers

Two questions came out of triage. Both were put to the maintainer on 2026-12-04 in one dialog, after the commits above, with a preview of the text each choice would leave; each question said that nothing had to be decided now. The questions and answers, verbatim:

> Ticket 31, research file, Fit → D1 (UUIDv7, RFC 9562). This is the file's only "justifies"; the other 13 comparables only inform. Each round of the second review challenged it, and it was narrowed to the RFC's own words. Under CONTEXT.md, "justifies" needs a reason the authors stated that fits with no Inferred step. The specification leaves `uuid_v7` a black box, and the RFC lets an implementation consult a registry, so only the format-level claim is clean. Research 12 gave the same verdict for the run id as a UUID. Nothing has to be decided now: either wording leaves the specification and every open question untouched. Keep "justifies" or make it "informs"?

Choices: "Keep justifies", "Make it informs", "Decide later". Answer: "Keep justifies", with the note: "If it helps or is relevant, note that UUIDv7 is being requested and is required because it is sortable and is generally considered friendly to BTree's (indexes and such).  Which are useful and meaningful properties that, in general, I believe should be maintained unless there's a good reason not to." The verdict stays; the note is recorded in the research file under D1's fit, beside the RFC's own index-locality reason (D1.14), as bearing on research 12's condition for version 7, not as a decision.

> Ticket 31: Apache Pulsar and MQTT 5.0. Both reviews pointed them out, and triage confirmed both once. Pulsar's broker refuses a second producer with the same explicitly chosen name on one topic, with a stated reason (deduplication by producer name and sequence id). An MQTT 5.0 server closes an existing connection when another client connects with the same client id. Neither was examined as a comparable; both are listed under "Candidates not examined, or dropped", and Kafka is the one comparable in the file that coordinates producer identity. Nothing has to be decided now; the findings stand either way. Examine them, or leave them as listed?

Choices: "Leave as listed", "Examine Pulsar now", "Examine both now". Answer: "Leave as listed". Both stay under "Candidates not examined, or dropped".

What the questions were about, as triage put them:

1. **D1's verdict.** Every round of the second review challenged the one "justifies". It now justifies only this: "that a run id, as a UUID, can be made without requiring coordination (D1.4, D1.9)", the RFC's own words, with how `uuid_v7` is implemented, whether making an id can fail and whether a collision is detected moved out as properties of an implementation. Research 12 reached the same verdict on the run id as a UUID, and found that the RFC only informs the choice of version 7. Narrowed like that, does it stay **justifies**, or should it read **informs**? Answered above: it stays **justifies**.
2. **Apache Pulsar, and MQTT.** Both reviews pointed out that Pulsar's broker refuses a second producer with an explicitly chosen name on one topic, with a stated reason (deduplication by producer name and sequence id), and that MQTT 5.0 has a server close an existing connection with the same client id. Both were confirmed once at triage and are listed under "Candidates not examined, or dropped", not examined as comparables. Should either be examined as a comparable that chose coordination? Answered above: no; Kafka stays the one comparable in the file that does.

### Open points

- **The last round's fixes were not reviewed again.** `REVIEW.md` allows two rounds. The 72 edits after the first review's second round were in the diff the second review was given, and were reviewed there. The 29 edits after the second review's second round passed the quotation check, and the author read each of them and then "Fit" and "What the findings bear on" in full, but no reviewer saw them. Nor did any reviewer see the paragraph added under D1's fit after the maintainer's answer, with its quotation D1.14.
- **`agy` reviewed once.** Its quota ran out after the first round and had not reset by hand-back, so every later lens ran on Codex, with Astra and Sol alternating.
- **Sources not read.** Segment's documentation returned HTTP 403 and was not worked around, so its server's behaviour is Unverified. The IETF syslog archives, Beats' pull request history, Sentry's Relay and RFCs, Marquez, the Iglu server and the OpenTelemetry Collector's processors are among the leads not examined; each is listed in the file.
- **Unpinned pages.** Vendor pages, blog posts, two Google Docs exports and two Wayback Machine snapshots have no versioned form; the file lists them and gives the read date.
- **Read dates.** The sources were read on 2026-12-04 (UTC), which was 2026-12-03 in the maintainer's local time. The file gives the UTC date from the manifests.
- **Measurements.** Five follow-ups are listed; none was measured.

### Gates and files

- **Baseline**, at `bf6deef` on the untouched worktree, after `just sync` and `just install-allium`: `just check` ended "error: recipe `check` failed on line 473 with exit code 101", because `fuzz-build` found no `cargo fuzz`. After `just install-tools`, as the maintainer allowed, it ended "All checks passed and the worktree is unchanged."
- **At hand-back**, `just check` ends "All checks passed and the worktree is unchanged." and `git status --short` is empty.
- **Quotation check.** At the last check, after every review, each cited source was fetched again into an empty cache by the author's script: 498 blockquotes from 178 distinct links, 347 matching character for character, 143 once whitespace was collapsed and 8 once all whitespace was ignored, and none missing. Short phrases quoted inside sentences were checked by a second script; those it could not match were read by hand.
- **Files changed on the branch:** this ticket and `research/31-how-an-application-and-its-components-identify-themselves.md`. No other tracked file.
- **Scratch, not committed,** under `ai_tmp/`: the survey reports and their quotation registers (`31-survey/`), the saved sources and manifests (`31-sources/`), the author's fresh-fetch cache (`31-cache/`), the scripts (`31-scripts/`: the quotation and inline checkers, the transformer and the edit applier), every review, triage and reviewed draft (`client-spec-review/31/`), the preflight outputs and the maintainer's answers (`31-authorisation.md`).
