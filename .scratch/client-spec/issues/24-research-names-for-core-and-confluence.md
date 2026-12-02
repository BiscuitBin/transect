# 24: Research names for core and confluence

**Status:** handed back on 2026-12-01: findings in the research file, no name chosen; pushed and opened as pull request #18 at the maintainer's request

**Blocked by:** None (can start immediately).

**External precondition:** Web research must be authorised in the session that picks this up.

**What to build:** The maintainer can see what comparable systems call the component this specification calls a core, and the object it calls a confluence, so that a new name for core, and perhaps for confluence, can be borrowed from prior art. This ticket delivers findings. It chooses no name, does not edit the specification and adds no code.

The maintainer asked for it on 2026-12-01, in ticket 20, answering open question 18. Asked what core should become, they chose "Name it later", with the note: "Do some research to see if there are similar components in prior art that we could borrow names from." On confluence they wrote: "the name is accurate, and I like it, but I'm open to alternatives", and chose "Keep, still open". Establish is final.

Open question 18, after ticket 20: "What is core renamed to, and is there a better name than confluence? Settled: establish is final, and core is renamed. Confluence is a well-known product, and core already names the libtransect crate here. Until decided, this module uses confluence and core." Check it against `docs/specs/transect-client.allium` before relying on it.

What the two names stand for, from the specification's Vocabulary:

- **Core.** What establish gives a confluence for its duration: the production core, which stores rows through a data writer into local databases, or a fake core for tests, which records each write and its outcome. It is chosen at establish, one per run. "Core" already names the `libtransect` crate in this repository.
- **Confluence.** The object, created at global scope, that tables are declared against. Client handles are opened against it, and establish gives it a core.

What to investigate:

- **The component behind a facade.** What libraries with the same shape call the thing installed behind a global entry point for a duration, with a real and a test implementation: for example `log`'s logger, `metrics`' recorder, `tracing`'s subscriber and dispatch, OpenTelemetry's provider and SDK, and what Python's libraries call theirs.
- **The object things are declared against.** What comparables call the global object definitions are registered against: for example Prometheus's registry, OpenTelemetry's meter provider, and what schema-owning frameworks call theirs.
- **Each name's other meanings**, as research 16 did for the present names: trademarks, standard-library names and crates or packages of the same name in Rust and Python.

Where to start: `research/16-client-shape-and-failure-posture.md`, N1 to N3 (what confluence, establish and core already mean elsewhere), and A1 to A4, C1 to C3 and T1 to T10, which name the installed backends and test fakes of the facades it read.

Related open questions, by number and gist. Do not resolve them:

- 18: what core is renamed to, and whether there is a better name than confluence.

**Research file:** `research/24-names-for-core-and-confluence.md`, created by the agent that works this ticket. `CONTEXT.md`'s table of research files lists it. A name is not a behaviour, so "Citing a comparable" asks only for what each comparable calls the thing, checked from a primary source, and any stated reason its authors gave for the name.

**Adversarial review:** Follow `.scratch/client-spec/REVIEW.md` with the lenses for research, sources and reasoning, at one key moment: before hand-back. Questions to put to the reviewers:

1. Does each source show the name the file claims, at a named version?
2. Is each comparable's component really the same in kind: installed for a duration, with a real and a test implementation, or an object definitions are declared against?
3. Does the file choose or recommend a name?

- [x] The names comparables give each of the two components are listed, each checked from a primary source with its other meanings
- [x] The file chooses no name, and open question 18 is still open
- [x] A "Hand-back" section appended to this ticket summarises the findings and points to the research file
- [x] The adversarial review ran as `REVIEW.md` says, and the hand-back lists every finding with its verdict, its resolution and the reviewing model
- [x] No tracked file other than this ticket and its research file is changed, and no code is added

## Hand-back

The work is in `research/24-names-for-core-and-confluence.md`, beside the issues folder. This section summarises it. The file chooses no name, ranks none and recommends none; the specification is not edited, open question 18 is still open, and no code is added.

### Findings

- **What the two names stand for**, from the specification and the glossary at `8e0b4d1`, with line numbers. In the specification the confluence is an entity, and the core is not: it is the `core: CoreKind` attribute of a run, `production` or `fake`.
- **The kind test.** For each comparable the file reports three parts, each with its own quotation. For a core-kind comparable: installed behind a global entry point, for a duration, with a named real implementation and a named test implementation. For a confluence-kind comparable: an object at global scope, definitions declared against it, something later bound on it. Installed only once per process fails the second part.
- **A. The component behind a facade, 21 comparables.** Nine Rust (A1 to A9): `log`, `tracing` and `tracing-core`, `metrics`, OpenTelemetry Rust, `sentry`, `GlobalAlloc`, `cadence`, `slog`, `fastrace`. Twelve in Python, Go and Java (A10 to A21): CPython `logging`, OpenTelemetry Python, Sentry Python, `structlog`, Django, OpenFeature, SLF4J, zap, Go `log/slog`, Micrometer, Log4j 2, Logback. The names they use include logger, subscriber with a dispatcher, recorder, provider, hub, client and transport, sink, drain, reporter, handler, backend, binding, appender and core (`zapcore.Core`).
- **B. The object definitions are declared against, 17 comparables** (B1 to B17): the Prometheus registries in Python, Go and Rust, OpenTelemetry's `MeterProvider` and `Meter`, SQLAlchemy's `MetaData` and `registry`, Peewee's `Database` and `DatabaseProxy`, Pony's `Database`, Django's `apps`, Celery's app, Dagster's `Definitions`, Flask's `Blueprint`, Micrometer's `MeterRegistry` and FastAPI's `APIRouter`.
- **Reasons the authors gave for a word**, each quoted with its speaker. Found for "Provider" over "Registry" and "Factory" (OpenTelemetry's OTEP 76, where one author called a registry "passive"); zap's `Core` over `Facility`; `tracing`'s `Collector` and its verb form `Collect`; `metrics`' "recording"; OpenTelemetry Rust's `Sdk` prefix; Rust's `Global` type; and Flask's "blueprint". No reason was found for the other words; each section says where was looked.
- **C. What each name already means elsewhere, 36 names** (C1 to C36). For each: the Rust standard library, the Python standard library, the exact crate and PyPI project, a product of that name with its owner's trademark page where one was read, and this repository's own vocabulary. Several names are already terms here: collector, client, core, binding, app, definitions, database and registry.
- **The tables** under "The names at a glance" give, per comparable, the name, the three parts of the kind test and whether a reason was found, in the order of the survey.

Every blockquote was checked by machine as a substring of the saved text of the source its `Source:` line cites: 336 from 186 distinct links, at `05d8a5f`. A negative control, with one word changed and one link changed, failed both.

### Adversarial review

- **Reviewers.** The maintainer directed the tools for this ticket: "Request one review from Astra, Then request the other from Google's `agy` Neon." This departs from `REVIEW.md`, which names Codex or Claude Code.
  - *Sources lens:* Codex (codex-cli 0.172.0) with `gpt-6-astra`, in a read-only sandbox with live web search, at Codex's default effort, `medium`. Each session header recorded `model: gpt-6-astra` (sessions `01a234e3-a40e-7721-899f-82589db240f7` and `01a234f3-e394-76e3-8b24-919dacf50d94`). The second round's coverage note mentions "parallel A/B source reviewers"; the Codex log records no subagent launch and no model but the session's own.
  - *Reasoning lens:* `agy` 1.5.21, run with `--model gemini-4-neon-medium` (conversations `4d2c2bbf-8483-4e0d-b775-297c9e203909` and `c4651486-6094-4247-bb3a-0b7c2ec8273b`). Its JSON output carries no model field, so the evidence is the flag and the preflight's own answer, "Gemini 4 Neon (Medium)", not a session header. In `--mode plan` it could not open a link: plan mode refuses every shell command, and it has no URL-fetch tool. On the maintainer's two answers it ran in the default mode instead, from a scratch copy of the four files outside the worktree. That run had a session-only allow rule for `curl *` and deny rules for file writes and edits, never `--dangerously-skip-permissions`. A probe showed the deny rule refusing a write. After each round the copies' hashes and `git status` were unchanged.
- **Preflight.** Alongside the survey. Codex quoted the `version =` line of a pinned `log` 0.4.27 `Cargo.toml` in its preflight. `agy` confirmed its model in plan mode but could not fetch; it quoted the same line only in a later probe in the default mode, from an empty scratch directory, which is what led to the maintainer's second answer.
- **Triage.** Fresh Claude Code subagents on Claude Opus 5.5 (`claude-opus-5-5`), none of them the author or a reviewer: one per lens in the first round and one for both lenses in the second. They read the web read-only. The author ran on Claude Opus 5.5. The author applied each solution, fetched each new source into a manifest and re-ran the quotation check after each round.
- **Rounds.** Two, before hand-back: the first at `9ac7a7e`, with fixes in `fd22652`; the second at `fd22652`, with fixes in `05d8a5f`.
- **Coverage, from each review's own table.**
  - *Sources lens:* in the first round every link in A and B but one, A9's crate archive (4 of 5); in section C, 40 of 92, since no crates.io endpoint and some documentation pages loaded for it. In the second round every link in A, B and C and all 74 registry endpoints, except Microsoft's trademark URL, which answers 404, as the file says.
  - *Denominators.* A script compared each review's per-section count of distinct links with the file's at the commit it reviewed (`9ac7a7e`, `fd22652`). They match in every A and B row. In C the second round's counts add the crates.io and PyPI endpoints the file names in its tables; the first round gave C one total.
  - *Reasoning lens:* zero to three links per section, chosen for the verdicts it questioned. It could not see the repository files outside its scratch copy. The first triager checked all 31 repository quotations against `8e0b4d1` and found them right.
- **Files.** The findings, triage records, survey reports, manifests and saved sources are under `ai_tmp/client-spec-review/24/` and `ai_tmp/client-spec-research/24/`, which are not committed.

**Every finding, 21 in all.** One was judged invalid, and the invalid part of one other; the rest were valid, in whole or in part. None was out of scope.

| Round, lens | # | Finding | Verdict | Resolution |
| --- | --- | --- | --- | --- |
| 1, sources | 1 | A2 misses the reason given for the verb form `Collect` | Valid | hawkw's PR 1015 review quoted; table and closing section updated |
| 1, sources | 2 | B5 drops the MAY behind its part 3 | Valid | Quotation widened to keep the MAY; prose, table and closing section made conditional |
| 1, sources | 3 | The pinning claim overstates section C's live pages | Valid, and wider | Pins bullet narrowed to versioned sources; every live page listed with its read date |
| 1, sources | S1 to S5 | fastrace provenance, latest pins, registry values, omitted reasons | Refuted, or valid in part | Archive and files byte-identical; registry rows match the saved responses; unaudited pull request reviews added to "Leads not examined" |
| 1, reasoning | 1 | A12 counts a no-op test transport as a test form | Invalid | It is described as for tests and installed in the test client (`tests/conftest.py`); A8, A16 and A18 were graded down for no such description |
| 1, reasoning | 2 | A18 and A20 missing from "fit only in part"; A20's row has no verdicts | Valid | Both added; row given verdicts |
| 1, reasoning | 3 | Part 3 "holds" where the real implementation is unnamed (A5, A15, A19) | Valid in part | A5 names its transports, and parts 1 and 2 say which object; A15 graded "in part"; A19 names `PrometheusMeterRegistry` |
| 1, reasoning | 4 | B12 graded "in part" though its order is reversed | Valid | Graded "fails in order" |
| 1, reasoning | 5 | Section C omits SDK and five other names | Valid in part | The six were surveyed (C31 to C36); closing list completed |
| 1, reasoning | 6 | "Once per process" graded differently across sections | Valid | The test now says once per process fails part 2; A11 and A20 aligned |
| 1, reasoning | 7 | Closing summary misstates B's outcomes and the Python list | Valid | Both rewritten from the sections |
| 1, reasoning | 8 | A10 and A12 quotations do not show their verdicts | Valid | A10 quotes the `force` clause; A12 quotes 3.0.2's `api.py` and `scope.py` |
| 1, reasoning | S1 to S4 | Repository quotations, A14, B8, B10 | Refuted, or valid in part | All 31 repository lines match; A14's quotation extended |
| 2, sources | 1 | "No product is named" claims exceed the search | Valid | C13, C14 and C26 bounded to the sources searched |
| 2, reasoning | 1 | A12: scoped installs exist; the no-op test transport again | Valid in part | Part 2 quotes `init` and `new_scope`; part 3 unchanged, as in round 1 |
| 2, reasoning | 2 | A16's internal `reset()` graded "in part" against the test | Valid | Graded "fails" |
| 2, reasoning | 3 | A18's "replaceable" not shown by its quotation | Valid | `defaultLogger.Store(l)` quoted |
| 2, reasoning | 4 | A20's "once per process" not shown | Valid, and incomplete | `ProviderUtil` and `LogManager.setFactory` quoted; the replaceable `LoggerContextFactory` stated |
| 2, reasoning | 5 | The "fit only in part" rule does not match its entries | Valid | Rule restated; the nine entries kept |
| 2, reasoning | 6 | A5 credits `init`'s guard with restoring | Valid in part | It shuts the client down without restoring; quoted |
| 2, reasoning | 7 | A1 and A20 name real implementations without quoting them | Valid in part | Both quoted |
| 2, reasoning | 8 | "The 30 names" left in section C's method | Valid | Counts and separators corrected |
| 2, reasoning | 9 | A4's `Sdk` reason missing from the closing section; A10's row; `Collect` and `DeclarativeBase` | Valid in part | All three corrected; the two identifiers stated as having no C entry |

### Open points

- **The second round's fixes were not reviewed again.** `REVIEW.md` allows two rounds. The fixes in `05d8a5f`, and the edits after it made on the author's advisor's read (the read dates of the author's own fetches, the words without a C entry, section C's references to "Leads not examined", and this record), passed the quotation check and the gate and were read by the author, but no reviewer saw them.
- **Some words have no entry in section C.** Checked by script against the "Its name" cells: `Log` (A1), `Collect` (A2), "global", `Tracer`, "statsd", "wrapped", `zapcore`, `DeclarativeBase` and "API" in `APIRouter`; names given only in prose, such as `Gatherer` (B2), were not checked. The file lists them where section C opens.
- **Not read:** the trademark pages of Intel, Microsoft (404), the CNCF, Palantir, Epic Games and Netflix; the review threads of pull requests other than `tracing`'s 1015; Django's Trac. Each is under "Leads not examined" or "Unverified (names)".
- **The survey reports were not returned as files.** The harness asks subagents to return findings as text. Most returned their reports in parts, and the author saved them. Two wrote theirs into `ai_tmp/` through the shell instead: survey B on its own, and A-Python on a request from the author. The author then withdrew that request after Claude Code's permission classifier refused the same request to another subagent. All four are uncommitted scratch, and each was checked against its manifest by the author's own script.
- **Read dates.** The sources were read on 2026-12-02 (UTC), which was 2026-12-01 in the maintainer's local time. The subagents' reports gave the local date; the file gives the UTC date from the manifests.

### Gates and files

- **Baseline**, at `8e0b4d1` on the untouched worktree:

  > All checks passed and the worktree is unchanged.

- **At hand-back**, `just check` ends "All checks passed and the worktree is unchanged." and `git status --short` is empty.
- **Files changed on the branch:** this ticket and `research/24-names-for-core-and-confluence.md`. No other tracked file.
